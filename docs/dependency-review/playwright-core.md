# Dependency review: playwright-core

| | |
|---|---|
| **Name and version** | `playwright-core` 1.63.0, and the Chromium build it installs: Chrome Headless Shell 153.0.8010.12 (revision 1243) |
| **Kind** | Development dependency (tests only), and a browser that CI installs |
| **Used by** | `web-interface-tests`, in the `web` job |
| **Date reviewed** | 2026-12-30 |
| **Result** | Adopt |
| **Approved by** | Paul Hampson, 2026-12-30 |
| **Decision record** | [DR-0013](../decisions/DR-0013-host-tool-tests.md) |

## Why it is needed

The verification plan (section 3.5) names Playwright for the web page tests. It starts a real browser without a window,
clicks buttons, chooses files and reads the page. Nothing already in the repository can do that.

It is never part of the web page, the command-line tool or the firmware. The tests themselves run with Node's built-in
test runner, so Playwright's own runner is not needed.

## Findings

| Area | Finding | Source |
|---|---|---|
| **Age:** first release, latest release | First 2020-01-17, latest 1.66.1 on 2026-12-17. 1.63.0 is from 2026-09-04 | [npm registry](https://registry.npmjs.org/playwright-core) |
| **Stability:** version 1.0 or later, how often it breaks compatibility | Past 1.0. About one minor version a month in the second half of 2026. How often it breaks compatibility: not checked | [npm registry](https://registry.npmjs.org/playwright-core) |
| **Activity:** recent commits, response to issues | Five minor versions from July to December 2026. Commits and response time: not checked, because GitHub was not reachable from where the review was done | [npm registry](https://registry.npmjs.org/playwright-core) |
| **Reputation:** downloads, well-known users | Tens of millions of downloads a week. The figures found range from 53 to 87 million, with different dates | [Snyk](https://security.snyk.io/package/npm/playwright-core), [Socket](https://socket.dev/npm/package/playwright-core/overview/1.64.0) |
| **Governance:** who maintains it, how many people, what happens if one leaves | Microsoft. The package has five publishing accounts, two of them shared company accounts | [npm registry](https://registry.npmjs.org/playwright-core) |
| **Testing:** tests, CI, fuzzing | Not checked | - |
| **Documentation** | Guides and an API reference | [playwright.dev](https://playwright.dev/docs/library) |
| **Security:** RustSec and GitHub advisories, how past ones were handled, security policy | One relevant advisory found: CVE-2025-59288. Versions before 1.55.1 did not check the server's certificate when downloading some browsers. Fixed in 1.55.1. `npm audit` finds nothing for 1.63.0. Security policy: not checked | [OSV](https://osv.dev/vulnerability/GHSA-7mvr-c777-76hp), `npm audit` on 2026-12-30 |
| **Unsafe code** and build scripts | The package has no install script. The browser is downloaded only by a separate command, from Microsoft's server, and is a large program that this review does not cover | `package.json` of 1.63.0 |
| **Dependencies it brings in** | No other packages. It includes third-party code, listed in its `ThirdPartyNotices.txt` | [npm registry](https://registry.npmjs.org/playwright-core/1.63.0) |
| **Licence:** compatible with GPL-3.0? | Apache-2.0, which is compatible. It is not distributed with this project | [npm registry](https://registry.npmjs.org/playwright-core/1.63.0) |
| **Firmware only:** `no_std`, flash and RAM cost | Not applicable. It takes 14 MB on disk, and the browser 282 MB | Measured |

## Alternatives considered

| Alternative | Why it was not chosen |
|---|---|
| Write it ourselves | Driving a browser reliably is a large job |
| `@playwright/test` | The full test runner. It adds two packages, for features these few tests do not need |
| The Chrome already on GitHub's runners, driven by `playwright-core` | Saves a download, but its version changes without a pull request, so a test could start to fail with no change here |
| `puppeteer-core` | Similar. The verification plan names Playwright |
| Selenium with `chromedriver` | Needs a driver that matches the browser, and more code for waiting |
| Run the page's script in Node, without a browser | Not the real page. It would not have found the module fault described in the decision record |

## Risks and conclusion

- **The download server is unavailable.** The `web` job fails, and is run again. Nothing else depends on it.
- **A changed package.** `package-lock.json` holds a hash of the package, and `npm ci` checks it. The browser has no hash
  in this repository. The `web` job has read-only access to the repository and no secrets.
- **Old browser.** The version is fixed until someone updates it. It opens only the page being tested.
- **1.63.0, not the latest.** It is the version tried for this review. Its fixes are newer than the advisory above.
- **Replacing it** would mean rewriting one small group of tests.

**Recommendation:** adopt 1.63.0 as a development dependency of the web page tests only.
