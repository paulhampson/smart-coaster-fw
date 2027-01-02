// Copyright (C) 2026 Paul Hampson
//
// This program is free software: you can redistribute it and/or modify it under
// the terms of the GNU General Public License version 3 as  published by the
// Free Software Foundation.
//
// This program is distributed in the hope that it will be useful, but WITHOUT
// ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS
// FOR A PARTICULAR PURPOSE.  See the GNU General Public License for more
// details.
//
// You should have received a copy of the GNU General Public License along with
// this program.  If not, see <https://www.gnu.org/licenses/>.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

mod check_version;
mod coverage;
mod image_version;
mod size;
mod test_code;

/// The test programs of `smartcoaster-core` that compare screens with reference images
const GOLDEN_TESTS: [&str; 5] = [
    "golden_monitoring",
    "golden_menu",
    "golden_settings",
    "golden_error_log",
    "golden_bootloader",
];

/// The computer that a coaster under test is connected to can be a Raspberry Pi. This target needs no C compiler and no
/// system library, so any computer can build for it
const ON_TARGET_COMPUTER: &str = "aarch64-unknown-linux-musl";

/// Where `web-interface/index.html` loads the web module from, in the repository
const WASM_OUTPUT: &str = "web-interface/pkg";

static BOOTLOADER_CODE: test_code::Image = test_code::Image {
    name: "smartcoaster-bootloader",
    elf_path: "target/thumbv6m-none-eabi/release/smartcoaster-bootloader",
    for_tests: false,
};

static APPLICATION_CODE: test_code::Image = test_code::Image {
    name: "smartcoaster-application",
    elf_path: "target/thumbv6m-none-eabi/release/smartcoaster-application",
    for_tests: false,
};

/// Has its own build profile, so that its files cannot be taken for a release
static TEST_IMAGE_CODE: test_code::Image = test_code::Image {
    name: "test image",
    elf_path: "target/thumbv6m-none-eabi/test-image/smartcoaster-application",
    for_tests: true,
};

/// For firmware that is tested on a coaster. Tests look for errors in its log, so a level in the shell must not remove them
const LOG_LEVEL: (&str, &str) = ("DEFMT_LOG", "info");

#[derive(Debug)]
enum BuildTarget {
    Bootloader,
    Application,
    TestImage,
    FirmwareLoaderCli,
    HostCore,
    OnTarget,
    Both,
}

#[derive(Debug)]
enum Command_ {
    Build(BuildTarget),
    Flash(BuildTarget),
    Run(BuildTarget, Vec<String>),
    Help,
    Attach(BuildTarget),
    Wasm {
        release: bool,
        output: Option<PathBuf>,
    },
    Size {
        target: BuildTarget,
        update: bool,
    },
    TestCode(&'static test_code::Image),
    UpdateGolden,
    Coverage,
    CheckVersion {
        tag: Option<String>,
    },
    /// With the options for the test program
    OnTarget(Vec<String>),
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        print_usage();
        std::process::exit(1);
    }

    let command = parse_command(&args[1..]);

    if let Err(e) = command {
        eprintln!("Error parsing command: {}", e);
        print_usage();
        std::process::exit(1);
    }

    if let Err(e) = execute_command(command.unwrap()) {
        eprintln!("Error executing command: {}", e);
        std::process::exit(1);
    }
}

fn parse_command(args: &[String]) -> Result<Command_, String> {
    if args.is_empty() {
        return Err("No command provided".to_string());
    }

    match args[0].as_str() {
        "attach" => {
            let target = if args.len() > 1 {
                parse_build_target(&args[1])?
            } else {
                return Err("run command requires a target (bootloader or application)".to_string());
            };
            match target {
                BuildTarget::Bootloader | BuildTarget::Application => Ok(Command_::Attach(target)),
                _ => Err("run command only supports bootloader, application".to_string()),
            }
        }
        "build" => {
            let target = if args.len() > 1 {
                parse_build_target(&args[1])?
            } else {
                BuildTarget::Both
            };
            Ok(Command_::Build(target))
        }
        "flash" => {
            let target = if args.len() > 1 {
                parse_build_target(&args[1])?
            } else {
                BuildTarget::Both
            };
            Ok(Command_::Flash(target))
        }
        "run" => {
            let target = if args.len() > 1 {
                parse_build_target(&args[1])?
            } else {
                return Err("run command requires a target (bootloader, application, or firmware-loader-cli)".to_string());
            };
            match target {
                BuildTarget::Both => {
                    Err("run command only supports bootloader, application, or firmware-loader-cli, not both".to_string())
                }
                _ => {
                    // Collect any additional arguments after the target
                    let extra_args = if args.len() > 2 {
                        args[2..].to_vec()
                    } else {
                        Vec::new()
                    };
                    Ok(Command_::Run(target, extra_args))
                }
            }
        }
        "wasm" => {
            let mut release = false;
            let mut output = None;

            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--release" | "-r" => release = true,
                    "--output" | "-o" => {
                        if i + 1 < args.len() {
                            output = Some(PathBuf::from(&args[i + 1]));
                            i += 1;
                        } else {
                            return Err("--output requires a path argument".to_string());
                        }
                    }
                    _ => return Err(format!("Unknown wasm flag: {}", args[i])),
                }
                i += 1;
            }

            Ok(Command_::Wasm { release, output })
        }
        "size" => {
            let mut target = BuildTarget::Both;
            let mut update = false;
            for arg in &args[1..] {
                match arg.as_str() {
                    "--update" => update = true,
                    _ => target = parse_build_target(arg)?,
                }
            }
            match target {
                BuildTarget::Bootloader | BuildTarget::Application | BuildTarget::Both => {
                    Ok(Command_::Size { target, update })
                }
                _ => Err("size command only supports bootloader, application or both".to_string()),
            }
        }
        "test-code" => match args.get(1).map(|arg| parse_build_target(arg)) {
            Some(Ok(BuildTarget::Bootloader)) => Ok(Command_::TestCode(&BOOTLOADER_CODE)),
            Some(Ok(BuildTarget::Application)) => Ok(Command_::TestCode(&APPLICATION_CODE)),
            Some(Ok(BuildTarget::TestImage)) => Ok(Command_::TestCode(&TEST_IMAGE_CODE)),
            _ => Err("test-code needs bootloader, application or test-image".to_string()),
        },
        "update-golden" => match args.get(1) {
            Some(arg) => Err(format!("Unknown update-golden argument: {}", arg)),
            None => Ok(Command_::UpdateGolden),
        },
        "coverage" => match args.get(1) {
            Some(arg) => Err(format!("Unknown coverage argument: {}", arg)),
            None => Ok(Command_::Coverage),
        },
        "check-version" => match &args[1..] {
            [] => Ok(Command_::CheckVersion { tag: None }),
            [tag] => Ok(Command_::CheckVersion {
                tag: Some(tag.clone()),
            }),
            _ => Err("check-version takes one tag at most".to_string()),
        },
        "on-target" => Ok(Command_::OnTarget(args[1..].to_vec())),
        "help" => Ok(Command_::Help),
        _ => Err(format!("Unknown command: {}", args[0])),
    }
}

fn parse_build_target(target: &str) -> Result<BuildTarget, String> {
    match target {
        "bootloader" => Ok(BuildTarget::Bootloader),
        "application" => Ok(BuildTarget::Application),
        "test-image" => Ok(BuildTarget::TestImage),
        "firmware-loader-cli" => Ok(BuildTarget::FirmwareLoaderCli),
        "host-core" => Ok(BuildTarget::HostCore),
        "on-target" => Ok(BuildTarget::OnTarget),
        "both" => Ok(BuildTarget::Both),
        _ => Err(format!("Unknown target: {}", target)),
    }
}

fn execute_command(cmd: Command_) -> Result<(), String> {
    match cmd {
        Command_::Build(target) => build(&target),
        Command_::Flash(target) => flash(&target),
        Command_::Run(target, extra_args) => run(&target, extra_args),
        Command_::Attach(target) => attach(&target),
        Command_::Wasm { release, output } => build_wasm(release, output.as_deref()),
        Command_::Size { target, update } => check_size(&target, update),
        Command_::TestCode(image) => test_code::run(image),
        Command_::UpdateGolden => update_golden(),
        Command_::Coverage => coverage::run(),
        Command_::CheckVersion { tag } => check_version::run(tag.as_deref()),
        Command_::OnTarget(args) => test_on_target(args),
        Command_::Help => {
            print_usage();
            Ok(())
        }
    }
}

fn build(target: &BuildTarget) -> Result<(), String> {
    match target {
        BuildTarget::Bootloader => {
            println!("Building bootloader...");
            run_cargo_build("smartcoaster-bootloader", "thumbv6m-none-eabi")?;
            generate_bootloader_bin()?;
            println!("✓ Bootloader built successfully");
        }
        BuildTarget::Application => {
            println!("Building application...");
            run_cargo_build("smartcoaster-application", "thumbv6m-none-eabi")?;
            generate_application_bin(APPLICATION_CODE.elf_path)?;
            println!("✓ Application built successfully");
        }
        BuildTarget::TestImage => {
            println!("Building test image...");
            run_test_image_build()?;
            generate_application_bin(TEST_IMAGE_CODE.elf_path)?;
            println!("✓ Test image built successfully. Never release it");
        }
        BuildTarget::FirmwareLoaderCli => {
            println!("Building firmware-loader-cli...");
            run_cargo_build("firmware-loader-cli", "x86_64-unknown-linux-gnu")?;
            println!("✓ Firmware-loader-cli built successfully");
        }
        BuildTarget::HostCore => {
            println!("Building host-core...");
            run_cargo_build("smartcoaster-host-core", "x86_64-unknown-linux-gnu")?;
            println!("✓ Host-core built successfully");
        }
        BuildTarget::OnTarget => {
            println!("Building the on-target test program for 64-bit ARM Linux...");
            build_on_target_program()?;
        }
        BuildTarget::Both => {
            println!("Building bootloader...");
            run_cargo_build("smartcoaster-bootloader", "thumbv6m-none-eabi")?;
            generate_bootloader_bin()?;
            println!("✓ Bootloader built successfully");
            println!("Building application...");
            run_cargo_build("smartcoaster-application", "thumbv6m-none-eabi")?;
            generate_application_bin(APPLICATION_CODE.elf_path)?;
            println!("✓ Application built successfully");
        }
    }
    Ok(())
}

fn check_size(target: &BuildTarget, update: bool) -> Result<(), String> {
    match target {
        BuildTarget::Bootloader => size::run(&[size::BOOTLOADER], update),
        BuildTarget::Application => size::run(&[size::APPLICATION], update),
        BuildTarget::Both => size::run(&[size::BOOTLOADER, size::APPLICATION], update),
        BuildTarget::TestImage
        | BuildTarget::FirmwareLoaderCli
        | BuildTarget::HostCore
        | BuildTarget::OnTarget => {
            unreachable!("Other targets should have been rejected in parse_command")
        }
    }
}

/// Rewrites the reference images of the screens. The tests do it, because they draw the screens.
fn update_golden() -> Result<(), String> {
    let mut core = Command::new("cargo");
    core.args(["test", "--package", "smartcoaster-core"]);
    for test in GOLDEN_TESTS {
        core.args(["--test", test]);
    }
    let mut simulated = Command::new("cargo");
    simulated.args(["test", "--profile", "sim", "--package", "smartcoaster-sim"]);
    simulated.args(["--test", "day", "--test", "error_log"]);
    for mut command in [core, simulated] {
        let status = command
            .env("UPDATE_GOLDEN", "1")
            .status()
            .map_err(|e| format!("Failed to run cargo test: {}", e))?;
        if !status.success() {
            return Err("The reference images were not all updated".to_string());
        }
    }
    println!("✓ Reference images updated. Look at each change with git before you commit it");
    Ok(())
}

fn flash(target: &BuildTarget) -> Result<(), String> {
    match target {
        BuildTarget::Bootloader => {
            println!("Building and flashing bootloader...");
            run_cargo_flash("smartcoaster-bootloader")?;
            println!("✓ Bootloader flashed successfully");
        }
        BuildTarget::Application => {
            println!("Building and flashing application...");
            run_cargo_flash("smartcoaster-application")?;
            println!("✓ Application flashed successfully");
        }
        BuildTarget::TestImage => return Err("the test image can only be built".to_string()),
        BuildTarget::OnTarget => {
            return Err("use `cargo xtask on-target` to test a coaster".to_string());
        }
        BuildTarget::FirmwareLoaderCli => {
            println!("Error: Cannot flash firmware-loader-cli (it's a host tool, not firmware)");
            return Err("firmware-loader-cli cannot be flashed".to_string());
        }
        BuildTarget::HostCore => {
            println!("Error: Cannot flash host-core (it's a library, not firmware)");
            return Err("host-core cannot be flashed".to_string());
        }
        BuildTarget::Both => {
            println!("Building and flashing bootloader...");
            run_cargo_flash("smartcoaster-bootloader")?;
            println!("✓ Bootloader flashed successfully");
            println!("Resetting device...");
            run_probe_rs_reset()?;
            println!("Building and flashing application...");
            run_cargo_flash("smartcoaster-application")?;
            println!("✓ Application flashed successfully");
        }
    }
    Ok(())
}

fn run(target: &BuildTarget, extra_args: Vec<String>) -> Result<(), String> {
    match target {
        BuildTarget::Bootloader => {
            println!("Building and running bootloader...");
            run_cargo_run("smartcoaster-bootloader", "thumbv6m-none-eabi", &[])?;
            println!("✓ Bootloader run completed");
        }
        BuildTarget::Application => {
            println!("Building and running application...");
            run_cargo_run("smartcoaster-application", "thumbv6m-none-eabi", &[])?;
            println!("✓ Application run completed");
        }
        BuildTarget::TestImage => return Err("the test image can only be built".to_string()),
        BuildTarget::OnTarget => {
            return Err("use `cargo xtask on-target` to test a coaster".to_string());
        }
        BuildTarget::FirmwareLoaderCli => {
            println!("Building and running firmware-loader-cli...");
            if extra_args.is_empty() {
                println!("Note: Consider providing a serial port as an argument");
                println!("Usage: cargo xtask run firmware-loader-cli -- <SERIAL_PORT>");
            }
            run_cargo_run(
                "firmware-loader-cli",
                "x86_64-unknown-linux-gnu",
                &extra_args,
            )?;
            println!("✓ Firmware-loader-cli run completed");
        }
        BuildTarget::HostCore => {
            println!("Error: Cannot run host-core (it's a library, not an executable)");
            return Err("host-core cannot be run directly".to_string());
        }
        BuildTarget::Both => {
            unreachable!("Both target should have been rejected in parse_command")
        }
    }
    Ok(())
}

fn attach(target: &BuildTarget) -> Result<(), String> {
    match target {
        BuildTarget::Bootloader => {
            println!("Attaching to bootloader...");
            run_probe_rs_attach("smartcoaster-bootloader")?;
            println!("✓ Bootloader attach completed");
        }
        BuildTarget::Application => {
            println!("Attaching to application...");
            run_probe_rs_attach("smartcoaster-application")?;
            println!("✓ Application attach completed");
        }
        BuildTarget::TestImage => {
            unreachable!("TestImage should have been rejected in parse_command")
        }
        BuildTarget::FirmwareLoaderCli => {
            unreachable!("FirmwareLoaderCli should have been rejected in parse_command")
        }
        BuildTarget::OnTarget => {
            unreachable!("OnTarget should have been rejected in parse_command")
        }
        BuildTarget::HostCore => {
            unreachable!("HostCore should have been rejected in parse_command")
        }
        BuildTarget::Both => {
            unreachable!("Both target should have been rejected in parse_command")
        }
    }
    Ok(())
}

fn run_cargo_build(package: &str, target: &str) -> Result<(), String> {
    run_build(release_build(package, target), package)
}

fn run_build(mut build: Command, name: &str) -> Result<(), String> {
    let status = build
        .status()
        .map_err(|e| format!("Failed to run cargo build: {}", e))?;

    if !status.success() {
        return Err(format!("Build failed for {name}"));
    }

    Ok(())
}

fn release_build(package: &str, target: &str) -> Command {
    let mut build = Command::new("cargo");
    build
        .args(["build", "--release"])
        .args(["--package", package])
        .args(["--target", target]);
    build
}

/// The release bootloader, for a test on a real coaster.
fn bootloader_build_for_tests() -> Command {
    let mut build = release_build("smartcoaster-bootloader", "thumbv6m-none-eabi");
    build.env(LOG_LEVEL.0, LOG_LEVEL.1);
    build
}

fn test_image_build() -> Command {
    let mut build = Command::new("cargo");
    build
        .args(["build", "--profile", "test-image"])
        .args(["--package", "smartcoaster-application"])
        .args(["--features", "test-cli"])
        .args(["--target", "thumbv6m-none-eabi"])
        .env(LOG_LEVEL.0, LOG_LEVEL.1);
    build
}

fn run_test_image_build() -> Result<(), String> {
    run_build(test_image_build(), "the test image")
}

fn build_on_target_program() -> Result<(), String> {
    let add_target = format!("It needs `rustup target add {ON_TARGET_COMPUTER}`");
    let mut build = Command::new("cargo");
    build
        .args(["build", "--profile", "sim"])
        .args(["--package", "smartcoaster-on-target"])
        .args(["--target", ON_TARGET_COMPUTER]);
    run_build(build, "the on-target test program").map_err(|e| format!("{e}. {add_target}"))?;
    println!("✓ Built target/{ON_TARGET_COMPUTER}/sim/smartcoaster-on-target");

    let mut build = release_build("firmware-loader-cli", ON_TARGET_COMPUTER);
    // libudev is a system library, which this computer does not have for the other one
    build.arg("--no-default-features");
    run_build(build, "firmware-loader-cli")?;
    println!("✓ Built target/{ON_TARGET_COMPUTER}/release/firmware-loader-cli");

    build_never_confirms()?;
    println!("✓ Built {NEVER_CONFIRMS_PATH}");
    Ok(())
}

const LOADER_PATH: &str = "target/release/firmware-loader-cli";
const NEVER_CONFIRMS_PATH: &str = "target/thumbv6m-none-eabi/release/smartcoaster-never-confirms";

/// For the computer that this runs on.
fn build_loader() -> Result<(), String> {
    let mut build = Command::new("cargo");
    build.args(["build", "--release", "--package", "firmware-loader-cli"]);
    run_build(build, "firmware-loader-cli")
}

fn build_never_confirms() -> Result<(), String> {
    run_cargo_build("smartcoaster-never-confirms", "thumbv6m-none-eabi")
}

type FirmwareBuild = fn() -> Result<(), String>;

/// The files that the test program needs and was not given: its option for the file, and the file.
fn missing_images(args: &[String]) -> Vec<(&'static str, (&'static str, FirmwareBuild))> {
    let has = |option: &str| args.iter().any(|arg| arg == option);
    if has("--list") || has("--help") {
        return Vec::new();
    }
    let build_bootloader: FirmwareBuild =
        || run_build(bootloader_build_for_tests(), "smartcoaster-bootloader");
    let images: [(_, (_, FirmwareBuild)); 2] = if has("--release") {
        [
            ("--loader", (LOADER_PATH, build_loader)),
            (
                "--never-confirms",
                (NEVER_CONFIRMS_PATH, build_never_confirms),
            ),
        ]
    } else {
        [
            ("--bootloader", (BOOTLOADER_CODE.elf_path, build_bootloader)),
            ("--image", (TEST_IMAGE_CODE.elf_path, run_test_image_build)),
        ]
    };
    let images = images.into_iter();
    images.filter(|(option, _)| !has(option)).collect()
}

/// Whether the test program must be told which commit the files of a release are from.
fn needs_commit(args: &[String]) -> bool {
    let has = |option: &str| args.iter().any(|arg| arg == option);
    has("--release") && !has("--commit")
}

/// The whole hash of the commit that is checked out.
fn checked_out_commit() -> Result<String, String> {
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .map_err(|e| format!("Failed to run git: {e}"))?;
    if !output.status.success() {
        return Err("git does not know the commit. Give it with --commit".to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Tests the coaster that is connected. Ends with the exit code of the test program, which has said what is wrong.
fn test_on_target(mut args: Vec<String>) -> Result<(), String> {
    for (option, (elf_path, build)) in missing_images(&args) {
        build()?;
        args.extend([option.to_string(), elf_path.to_string()]);
    }
    if needs_commit(&args) {
        args.extend(["--commit".to_string(), checked_out_commit()?]);
    }
    let status = Command::new("cargo")
        .args(["run", "--quiet", "--profile", "sim"])
        .args(["--package", "smartcoaster-on-target", "--"])
        .args(args)
        .status()
        .map_err(|e| format!("Failed to run cargo run: {}", e))?;
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}

fn run_cargo_flash(package: &str) -> Result<(), String> {
    let status = Command::new("cargo")
        .args([
            "flash",
            "--release",
            "--package",
            package,
            "--target",
            "thumbv6m-none-eabi",
            "--chip",
            "RP2040",
        ])
        .status()
        .map_err(|e| format!("Failed to run cargo flash: {}", e))?;

    if !status.success() {
        return Err(format!("Flash failed for {}", package));
    }

    Ok(())
}

fn run_cargo_run(package: &str, target: &str, extra_args: &[String]) -> Result<(), String> {
    let mut cmd = Command::new("cargo");
    cmd.args(["run", "--release", "--package", package, "--target", target]);

    // Add separator and extra arguments if provided
    if !extra_args.is_empty() {
        cmd.arg("--");
        for arg in extra_args {
            cmd.arg(arg);
        }
    }

    let status = cmd
        .status()
        .map_err(|e| format!("Failed to run cargo run: {}", e))?;

    if !status.success() {
        return Err(format!("Run failed for {}", package));
    }

    Ok(())
}

/// For the application, and for the test image, which is the application too.
fn generate_application_bin(elf_path: &str) -> Result<(), String> {
    image_version::check(
        "smartcoaster-application",
        &generate_bin(elf_path)?,
        image_version::FIND_APPLICATION,
    )
}

fn generate_bootloader_bin() -> Result<(), String> {
    image_version::check(
        BOOTLOADER_CODE.name,
        &generate_bin(BOOTLOADER_CODE.elf_path)?,
        image_version::FIND_BOOTLOADER,
    )
}

/// Puts the `.bin` file beside the ELF file, and gives its path.
fn generate_bin(elf_path: &str) -> Result<PathBuf, String> {
    let elf_path = PathBuf::from(elf_path);
    let bin_path = elf_path.with_extension("bin");

    if !elf_path.exists() {
        return Err(format!("ELF binary not found at {}", elf_path.display()));
    }

    println!("Generating .bin file for {}...", elf_path.display());

    let output = Command::new("arm-none-eabi-objcopy")
        .args([
            "-O",
            "binary",
            elf_path.to_str().unwrap(),
            bin_path.to_str().unwrap(),
        ])
        .output()
        .map_err(|e| {
            format!(
                "Failed to run arm-none-eabi-objcopy: {}. Make sure arm-none-eabi-objcopy is installed.",
                e
            )
        })?;

    if !output.status.success() {
        return Err(format!(
            "Failed to generate .bin file for {}:\n{}",
            elf_path.display(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    println!("✓ Generated {}", bin_path.display());
    Ok(bin_path)
}

fn run_probe_rs_reset() -> Result<(), String> {
    let output = Command::new("probe-rs")
        .args(["reset", "--chip", "RP2040"])
        .output()
        .map_err(|e| format!("Failed to run probe-rs reset: {}", e))?;

    if !output.status.success() {
        return Err(format!(
            "Reset failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    Ok(())
}

fn run_probe_rs_attach(package: &str) -> Result<(), String> {
    let elf_path = PathBuf::from(format!("target/thumbv6m-none-eabi/release/{}", package));

    if !elf_path.exists() {
        return Err(format!(
            "ELF binary not found at {}. Build the project first using 'cargo xtask build'.",
            elf_path.display()
        ));
    }

    let status = Command::new("probe-rs")
        .args(["attach", "--chip", "RP2040", elf_path.to_str().unwrap()])
        .status()
        .map_err(|e| format!("Failed to run probe-rs attach: {}", e))?;

    if !status.success() {
        return Err(format!("Attach failed for {}", package));
    }

    Ok(())
}

/// The full path of the folder for the web module. `wasm-pack` starts a relative path from the crate
/// that it builds, which is neither the repository nor the folder the user is in.
fn wasm_output_dir(output: Option<&Path>, repository: &Path, current_dir: &Path) -> PathBuf {
    match output {
        Some(output) => current_dir.join(output),
        None => current_dir.join(repository).join(WASM_OUTPUT),
    }
}

fn build_wasm(release: bool, output: Option<&Path>) -> Result<(), String> {
    println!("🔨 Building WASM package for smartcoaster-host-core...");

    ensure_wasm_pack_installed()?;

    let smartcoaster_host_core = find_crate_dir("smartcoaster-host-core")?;

    let current_dir =
        env::current_dir().map_err(|e| format!("Failed to find the current folder: {}", e))?;
    let output = wasm_output_dir(output, &repository_dir(), &current_dir);

    let mut cmd = Command::new("wasm-pack");
    cmd.arg("build")
        .arg(&smartcoaster_host_core)
        .arg("--target")
        .arg("web")
        .arg("--out-dir")
        .arg(&output);

    if release {
        cmd.arg("--release");
        println!("📦 Building in release mode (optimized)...");
    } else {
        println!("📦 Building in dev mode (faster compilation)...");
    }

    let status = cmd
        .status()
        .map_err(|e| format!("Failed to build WASM package: {}", e))?;

    if !status.success() {
        return Err("WASM build failed".to_string());
    }

    println!("✓ WASM package built successfully at: {}", output.display());
    println!("\n📝 Next steps:");
    println!("  1. Serve the web interface: python3 -m http.server --directory web-interface");
    println!("  2. Open http://localhost:8000 in your browser");

    Ok(())
}

fn ensure_wasm_pack_installed() -> Result<(), String> {
    let output = Command::new("wasm-pack").arg("--version").output();

    if output.is_err() {
        return Err("wasm-pack is not installed. Install it with:\n\
                cargo install wasm-pack\n"
            .to_string());
    }

    Ok(())
}

fn repository_dir() -> PathBuf {
    let manifest_path = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".to_string());

    PathBuf::from(&manifest_path)
        .parent()
        .unwrap_or(&PathBuf::from("."))
        .to_path_buf()
}

fn find_crate_dir(crate_name: &str) -> Result<PathBuf, String> {
    let crate_path = repository_dir().join(crate_name);

    if !crate_path.exists() {
        return Err(format!(
            "Crate directory not found: {}",
            crate_path.display()
        ));
    }

    Ok(crate_path)
}

fn print_usage() {
    eprintln!(
        "Usage: cargo xtask <COMMAND> [TARGET]\n\
         \n\
         Commands:\n\
         \tbuild       Build the specified target or both (generates .bin files)\n\
         \tflash       Build and flash the specified target or both\n\
         \trun         Build and run the specified target (bootloader, application, or firmware-loader-cli)\n\
         \tattach      Attach to the specified target with probe-rs (bootloader or application)\n\
         \tsize        Check the built firmware against its flash limits and static RAM baseline\n\
         \ttest-code   Check that the built bootloader or application has no test commands, or that the test image has\n\
         \ton-target   Test the coaster that is connected. It erases the coaster's settings and history\n\
         \tcoverage    Check that every requirement that is built has a test\n\
         \tcheck-version [TAG]  Check the versions of the package and its parts, and a release tag\n\
         \tupdate-golden  Accept the current screens as the reference images\n\
         \thelp        Show this help message\n\
         \n\
         Targets:\n\
         \tbootloader              Build/flash/run/attach the bootloader\n\
         \tapplication             Build/flash/run/attach the application\n\
         \ttest-image              Build the application with the test commands. Never release it\n\
         \tfirmware-loader-cli     Build/run the firmware-loader-cli (x86_64)\n\
         \ton-target               Build the on-target test program, and the files it needs, for 64-bit ARM Linux, such as a Raspberry Pi\n\
         \tboth                    Build/flash both (bootloader and application, default if target not specified for build/flash)\n\
         \n\
         Examples:\n\
         \tcargo xtask build                                    # Build both with .bin generation\n\
         \tcargo xtask build bootloader                         # Build bootloader only with .bin generation\n\
         \tcargo xtask build application                        # Build application only with .bin generation\n\
         \tcargo xtask build firmware-loader-cli                # Build firmware-loader-cli for x86_64\n\
         \tcargo xtask flash                                    # Flash both\n\
         \tcargo xtask flash bootloader                         # Flash bootloader only\n\
         \tcargo xtask flash application                        # Flash application only\n\
         \tcargo xtask run bootloader                           # Run bootloader with probe-rs\n\
         \tcargo xtask run application                          # Run application with probe-rs\n\
         \tcargo xtask run firmware-loader-cli /dev/ttyUSB0     # Run firmware-loader-cli with serial port\n\
         \tcargo xtask run firmware-loader-cli --log-level DEBUG /dev/ttyUSB0  # Run with DEBUG log level\n\
         \tcargo xtask attach                                   # Attach to application with probe-rs\n\
         \tcargo xtask attach bootloader                        # Attach to bootloader with probe-rs\n\
         \tcargo xtask attach application                       # Attach to application with probe-rs\n\
         \tcargo xtask size                                     # Check the size of both, after building\n\
         \tcargo xtask size --update                            # Accept the current static RAM as the baseline\n\
         \tcargo xtask test-code application                    # Check that a release has no test commands, after building\n\
         \tcargo xtask on-target                                # Build the firmware and run all tests on the coaster\n\
         \tcargo xtask on-target --release <folder> --previous <folder>  # Test the files of a release on the coaster\n\
         \tcargo xtask on-target --help                         # Show the options for tests on the coaster\n\
         \nWASM/WEB EXAMPLES:\n\
         \tcargo xtask wasm                                     # Build WASM (dev mode)\n\
         \tcargo xtask wasm --release                           # Build WASM (release/optimized)\n\
         \tcargo xtask wasm -o ./dist                           # Build WASM to custom directory\n\
         \n\
         \tcargo xtask help                                     # Show this help message"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command_, String> {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        parse_command(&args)
    }

    /// The folder given to `wasm-pack` for a command run from `current_dir`
    fn wasm_output(args: &[&str], repository: &Path, current_dir: &Path) -> PathBuf {
        match parse(args) {
            Ok(Command_::Wasm { output, .. }) => {
                wasm_output_dir(output.as_deref(), repository, current_dir)
            }
            other => panic!("Not a wasm command: {:?}", other),
        }
    }

    #[test]
    fn wasm_goes_where_the_web_page_loads_it_by_default() {
        let repository = env::temp_dir().join("repository");
        let elsewhere = repository.join("web-interface-tests");
        assert_eq!(
            wasm_output(&["wasm", "--release"], &repository, &elsewhere),
            repository.join("web-interface").join("pkg")
        );
    }

    #[test]
    fn relative_wasm_output_starts_from_the_current_folder() {
        let repository = env::temp_dir().join("repository");
        let elsewhere = env::temp_dir().join("elsewhere");
        assert_eq!(
            wasm_output(&["wasm", "-o", "./dist"], &repository, &elsewhere),
            elsewhere.join("dist")
        );
    }

    #[test]
    fn full_wasm_output_path_is_kept() {
        let repository = env::temp_dir().join("repository");
        let elsewhere = env::temp_dir().join("elsewhere");
        let full = env::temp_dir().join("full").join("pkg");
        assert_eq!(
            wasm_output(
                &["wasm", "--output", full.to_str().unwrap()],
                &repository,
                &elsewhere
            ),
            full
        );
    }

    /// `wasm-pack` cannot watch files, so there is no such command (DR-0056)
    #[test]
    fn wasm_watch_is_not_a_command() {
        assert_eq!(
            parse(&["wasm-watch"]).unwrap_err(),
            "Unknown command: wasm-watch"
        );
        assert!(matches!(parse(&["wasm"]), Ok(Command_::Wasm { .. })));
    }

    #[test]
    fn size_checks_both_images_by_default() {
        assert!(matches!(
            parse(&["size"]),
            Ok(Command_::Size {
                target: BuildTarget::Both,
                update: false
            })
        ));
    }

    #[test]
    fn size_accepts_target_and_update_in_any_order() {
        for args in [
            ["size", "bootloader", "--update"],
            ["size", "--update", "bootloader"],
        ] {
            assert!(matches!(
                parse(&args),
                Ok(Command_::Size {
                    target: BuildTarget::Bootloader,
                    update: true
                })
            ));
        }
    }

    #[test]
    fn update_golden_takes_no_arguments() {
        assert!(matches!(
            parse(&["update-golden"]),
            Ok(Command_::UpdateGolden)
        ));
        assert!(parse(&["update-golden", "menu"]).is_err());
    }

    #[test]
    fn coverage_takes_no_arguments() {
        assert!(matches!(parse(&["coverage"]), Ok(Command_::Coverage)));
        assert!(parse(&["coverage", "MON-01"]).is_err());
    }

    #[test]
    fn size_rejects_unknown_arguments_and_host_tools() {
        assert!(parse(&["size", "--other"]).is_err());
        assert!(parse(&["size", "firmware-loader-cli"]).is_err());
        assert!(parse(&["size", "host-core"]).is_err());
    }

    #[test]
    fn test_code_takes_one_firmware_image() {
        for (name, for_tests) in [
            ("bootloader", false),
            ("application", false),
            ("test-image", true),
        ] {
            let Ok(Command_::TestCode(image)) = parse(&["test-code", name]) else {
                panic!("{name} was refused");
            };
            assert_eq!(image.for_tests, for_tests, "{name}");
        }
        assert!(parse(&["test-code"]).is_err());
        assert!(parse(&["test-code", "both"]).is_err());
        assert!(parse(&["test-code", "host-core"]).is_err());
    }

    fn missing_firmware(args: &[&str]) -> Vec<&'static str> {
        let Ok(Command_::OnTarget(args)) = parse(args) else {
            panic!("{args:?} was refused");
        };
        let images = missing_images(&args).into_iter();
        images.map(|(option, _)| option).collect()
    }

    #[test]
    fn on_target_builds_only_the_firmware_that_it_needs() {
        let both = ["--bootloader", "--image"];
        assert_eq!(missing_firmware(&["on-target"]), both);
        assert_eq!(missing_firmware(&["on-target", "--self-check"]), both);
        let given = ["on-target", "--image", "app.elf"];
        assert_eq!(missing_firmware(&given), ["--bootloader"]);
        let given = ["on-target", "--bootloader", "b.elf", "--image", "app.elf"];
        assert_eq!(missing_firmware(&given), [""; 0]);
        for option in ["--list", "--help"] {
            assert_eq!(missing_firmware(&["on-target", option]), [""; 0]);
        }
        let release = ["on-target", "--release", "files"];
        let for_updates = ["--loader", "--never-confirms"];
        assert_eq!(missing_firmware(&release), for_updates);
        let given = [&release[..], &["--loader", "tool"]].concat();
        assert_eq!(missing_firmware(&given), ["--never-confirms"]);
        let help = [&release[..], &["--help"]].concat();
        assert_eq!(missing_firmware(&help), [""; 0]);
    }

    #[test]
    fn a_release_is_expected_to_be_from_the_commit_that_is_checked_out() {
        let needs_commit = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
            needs_commit(&args)
        };
        assert!(needs_commit(&["--release", "files"]));
        assert!(!needs_commit(&["--release", "files", "--commit", "abc"]));
        assert!(!needs_commit(&["--only", "HT-01"]));

        let commit = checked_out_commit().unwrap();
        assert_eq!(commit.len(), 40, "{commit}");
        assert!(commit.chars().all(|c| c.is_ascii_hexdigit()), "{commit}");
    }

    #[test]
    fn a_log_level_in_the_shell_does_not_silence_the_firmware_under_test() {
        for build in [test_image_build(), bootloader_build_for_tests()] {
            let level = build.get_envs().find(|(name, _)| *name == "DEFMT_LOG");
            let level = level.and_then(|(_, value)| value);
            assert_eq!(level, Some("info".as_ref()), "{build:?}");
        }
    }

    #[test]
    fn the_on_target_program_can_only_be_built() {
        assert!(matches!(
            parse(&["build", "on-target"]),
            Ok(Command_::Build(BuildTarget::OnTarget))
        ));
        assert!(parse(&["size", "on-target"]).is_err());
        assert!(parse(&["attach", "on-target"]).is_err());
        assert!(execute_command(Command_::Flash(BuildTarget::OnTarget)).is_err());
        assert!(execute_command(Command_::Run(BuildTarget::OnTarget, vec![])).is_err());
    }

    #[test]
    fn the_test_image_can_only_be_built() {
        assert!(matches!(
            parse(&["build", "test-image"]),
            Ok(Command_::Build(BuildTarget::TestImage))
        ));
        assert!(parse(&["size", "test-image"]).is_err());
        assert!(parse(&["attach", "test-image"]).is_err());
        assert!(execute_command(Command_::Flash(BuildTarget::TestImage)).is_err());
        assert!(execute_command(Command_::Run(BuildTarget::TestImage, vec![])).is_err());
    }
}
