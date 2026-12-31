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

// Joins the fake serial port in a page to a simulated coaster, which is a separate program.

import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {mkdtemp, readFile, rm, writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const SIMULATOR = path.join(here, '../target/debug/smartcoaster-bootloader-sim');

export const OLD_FIRMWARE = Buffer.from('old firmware');

/**
 * Connects a coaster in update mode to `page`, which must not have been opened yet.
 *
 * `rejectsImage` makes the coaster find a wrong hash. `unpluggedAtMessage` is the number of the message from the page
 * that never arrives, because the coaster is unplugged. `stopsReadingAtMessage` is the number of the message whose
 * sending never ends, `failsToSendAtMessage` the one whose sending fails, and `ignoresMessage` the one that the coaster never
 * answers. `isLost` is given the number of each message from the page, and says whether it is lost while the coaster stays
 * connected. `replace` is a list of messages from the coaster, each with the bytes that arrive instead of it.
 * `holdsAnswerToMessage` is the number of the message whose answer waits for `releaseAnswer`.
 *
 * Returns three functions. `flashAfterRestart` waits for the transfer to end, turns the coaster off and on, and gives what is
 * in the application's flash. `startAgain` waits for the coaster to stop, then starts it in update mode, without faults and
 * with its old firmware. `releaseAnswer` lets the answer that was held arrive.
 */
export async function connectCoaster(
    t, page, {
        rejectsImage = false, unpluggedAtMessage = Infinity, stopsReadingAtMessage = Infinity,
        failsToSendAtMessage = Infinity, ignoresMessage = Infinity, isLost = () => false, replace,
        holdsAnswerToMessage = Infinity,
    } = {}) {
    const folder = await mkdtemp(path.join(tmpdir(), 'coaster-'));
    const running = path.join(folder, 'running.bin');
    const result = path.join(folder, 'result.bin');
    await writeFile(running, OLD_FIRMWARE);

    let coaster;
    let exited;
    const start = (options) => {
        coaster = spawn(SIMULATOR, [...options, running, result], {stdio: ['pipe', 'pipe', 'inherit']});
        // Rejects if the program cannot be started
        exited = once(coaster, 'exit');
        exited.catch(() => {});
    };
    start(rejectsImage ? ['--wrong-hash'] : []);
    t.after(async () => {
        coaster.kill();
        await rm(folder, {recursive: true});
    });

    let messages = 0;
    await page.exposeFunction('sendToCoaster', async (bytes) => {
        messages += 1;
        if (isLost(messages)) {
            return;
        }
        if (messages === stopsReadingAtMessage) {
            await new Promise(() => {});
        } else if (messages === failsToSendAtMessage) {
            throw new Error('The device has been lost.');
        } else if (messages === ignoresMessage) {
            // Sent, but there will be no answer
        } else if (messages < unpluggedAtMessage) {
            coaster.stdin.write(Buffer.from(bytes));
        } else if (messages === unpluggedAtMessage) {
            coaster.stdin.end();
            await page.evaluate(() => window.fakePort.unplug());
        }
    });
    // A message can arrive in pieces, so only whole ones are compared and passed on
    let incomplete = Buffer.alloc(0);
    const replaced = (bytes) => {
        incomplete = Buffer.concat([incomplete, bytes]);
        const whole = [];
        while (incomplete.length >= 2 && incomplete.length >= 2 + incomplete.readUInt16BE()) {
            const length = 2 + incomplete.readUInt16BE();
            const message = incomplete.subarray(0, length);
            const change = replace.find(([from]) => message.equals(Buffer.from(from)));
            whole.push(change ? Buffer.from(change[1]) : message);
            incomplete = incomplete.subarray(length);
        }
        return Buffer.concat(whole);
    };
    let releaseAnswer;
    const released = new Promise((resolve) => {
        releaseAnswer = resolve;
    });
    const passOn = () => coaster.stdout.on('data', async (bytes) => {
        bytes = replace ? replaced(bytes) : bytes;
        // The coaster sends nothing more until the page has had this answer, so the order cannot change
        if (messages === holdsAnswerToMessage) {
            await released;
        }
        // Fails only if the page has closed, and then the test has ended
        page.evaluate((bytes) => window.fakePort.receive(bytes), [...bytes]).catch(() => {});
    });
    passOn();
    await page.addInitScript({path: path.join(here, 'fake-serial.js')});

    const flashAfterRestart = async () => {
        const [code] = await exited;
        if (code !== 0) {
            throw new Error(`The simulated coaster stopped with code ${code}`);
        }
        return readFile(result);
    };
    const startAgain = async () => {
        await exited;
        unpluggedAtMessage = Infinity;
        start([]);
        passOn();
    };
    return {flashAfterRestart, startAgain, releaseAnswer};
}
