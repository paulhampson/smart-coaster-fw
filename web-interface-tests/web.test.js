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

// WEB: the built web page in a real browser, connected to a simulated coaster.
//
// SITE_DIR is the folder of the built page, and SITE_VERSION the version it should show. Without them, the tests use
// ../web-interface, which has a placeholder for its version. Requirement IDs are in the test names.

import assert from 'node:assert/strict';
import path from 'node:path';
import {after, before, test} from 'node:test';
import {chromium} from 'playwright-core';
import {OLD_FIRMWARE, connectCoaster} from './coaster.js';
import {serveSite} from './site.js';

const SITE_DIR = path.resolve(process.env.SITE_DIR || path.join(import.meta.dirname, '../web-interface'));
const SITE_VERSION = process.env.SITE_VERSION || 'BUILD_VERSION';
const TIME_LIMIT_MS = 15_000;

/** An image in which neighbouring chunks differ. */
const image = (length) => Buffer.from(Array.from({length}, (_, i) => i % 251));
const RELEASE = {version: 'v9.8.7', image: image(3000)};

let server;
let browser;

before(async () => {
    server = await serveSite(SITE_DIR, RELEASE);
    browser = await chromium.launch();
});

after(async () => {
    await browser?.close();
    server?.close();
});

/** `beforeScript` is called with the page while its script is still held back, as on a slow connection. */
async function openPage(t, {beforeScript, ...options} = {}) {
    const page = await browser.newPage();
    t.after(() => page.close());
    page.setDefaultTimeout(TIME_LIMIT_MS);
    const coaster = await connectCoaster(t, page, options);
    const url = `http://127.0.0.1:${server.address().port}/`;
    if (beforeScript) {
        let release;
        const held = new Promise((resolve) => {
            release = resolve;
        });
        await page.route('**/pkg/*.js', async (route) => {
            await held;
            await route.continue();
        });
        await page.goto(url, {waitUntil: 'commit'});
        await beforeScript(page);
        release();
    } else {
        await page.goto(url);
    }
    await page.locator('#log', {hasText: 'Firmware Loader Ready'}).waitFor();
    return {page, ...coaster};
}

const chooseFile = (page, buffer) =>
    page.setInputFiles('#firmware-file', {name: 'firmware.bin', mimeType: 'application/octet-stream', buffer});

const connect = (page) => page.click('#connect-btn');

const waitForLog = (page, text) => page.locator('#log', {hasText: text}).waitFor();

/** Checks that an upload has failed, and that `message` is the only error in the log. */
async function assertFailsOnce(page, message) {
    await page.getByText('Status: Upload Failed').waitFor();
    // The last line after a failure
    await waitForLog(page, 'To try again');
    await assertErrors(page, [`Upload failed: ${message}`]);
}

const assertErrors = async (page, expected) => {
    const lines = await page.locator('#log .error').allInnerTexts();
    assert.deepEqual(lines.map((line) => line.replace(/^\[[\d:]+\] /, '')), expected);
};

const assertStarts = (flash, firmware) =>
    assert.ok(flash.subarray(0, firmware.length).equals(firmware), 'the wrong firmware starts');

const check = (name, run) => test(name, {timeout: 2 * TIME_LIMIT_MS}, run);

check('HOST-03: installs the latest release', async (t) => {
    const {page, flashAfterRestart} = await openPage(t);
    await page.click('#download-latest-btn');
    await waitForLog(page, `Downloaded ${RELEASE.version}`);
    await connect(page);

    await waitForLog(page, 'Firmware transfer completed');
    assertStarts(await flashAfterRestart(), RELEASE.image);
});

check('HOST-03: installs a local file', async (t) => {
    const {page, flashAfterRestart} = await openPage(t);
    await chooseFile(page, image(700));
    await connect(page);

    await waitForLog(page, 'Firmware transfer completed');
    assertStarts(await flashAfterRestart(), image(700));
});

check('HOST-03: the log says what to do after an upload', async (t) => {
    const {page} = await openPage(t);
    await chooseFile(page, image(3000));
    await connect(page);
    await waitForLog(page, 'Device disconnected');

    const advice = page.locator('#log .info:visible', {hasText: 'Please wait for device to load firmware and boot'});
    assert.equal(await advice.count(), 1, 'the user is not told to wait');
    // One of these for each chunk would hide the messages that matter
    assert.doesNotMatch(await page.locator('#log').innerText(), /Sent \d+ bytes/);
});

check('HOST-03: shows debug messages when asked', async (t) => {
    const {page} = await openPage(t);
    const box = page.getByLabel('Show debug messages');
    assert.equal(await box.count(), 1, 'there is no box to tick');
    assert.equal(await box.isChecked(), false);
    await chooseFile(page, image(3000));
    await connect(page);
    await waitForLog(page, 'Device disconnected');

    const debugLines = page.locator('#log .debug:visible');
    assert.equal(await debugLines.count(), 0, 'shown without being asked');

    await box.check();
    // The messages of the upload that has already ended
    assert.ok(await debugLines.filter({hasText: /Sent \d+ bytes/}).count() >= 12, 'earlier messages are missing');
    await page.waitForFunction(() => {
        const log = document.getElementById('log');
        return log.scrollTop > 0 && log.scrollHeight - log.scrollTop - log.clientHeight < 2;
    });

    await box.uncheck();
    assert.equal(await debugLines.count(), 0, 'still shown');
    assert.match(await page.locator('#log').innerText(), /Please wait for device/);
});

check('HOST-03: shows debug messages if asked before the page has loaded', async (t) => {
    const {page} = await openPage(t, {beforeScript: (page) => page.getByLabel('Show debug messages').check()});
    await chooseFile(page, image(700));
    await connect(page);
    await waitForLog(page, 'Device disconnected');

    assert.ok(await page.getByLabel('Show debug messages').isChecked());
    assert.notEqual(await page.locator('#log .debug:visible').count(), 0, 'ticked, but debug messages are hidden');
});

check('HOST-03: hidden debug messages do not scroll the log', async (t) => {
    const {page} = await openPage(t);
    // Enough lines that the log can scroll. The last file is 125 chunks
    for (let i = 0; i < 30; i++) {
        await chooseFile(page, image(32_000));
    }
    await page.locator('#log > :nth-child(32)').waitFor();
    await connect(page);

    const {scrollable, position, ended} = await page.evaluate(async () => {
        const log = document.getElementById('log');
        const frame = () => new Promise(requestAnimationFrame);
        const chunk = async (number) => {
            while (!log.textContent.includes(`Progress: ${number}/125`)) {
                await frame();
            }
        };
        // By now, the last line that the user can see has been added and scrolled to
        await chunk(5);
        await frame();
        await frame();
        const scrollable = log.scrollHeight > log.clientHeight;
        log.scrollTop = 0;
        await chunk(60);
        await frame();
        return {scrollable, position: log.scrollTop, ended: log.textContent.includes('Session ended')};
    });
    assert.ok(scrollable && !ended, 'the test did not look at the right time');
    assert.equal(position, 0, 'the log moved, although no line was added that the user can see');
});

/** Sends 3000 bytes, which is 12 chunks. Gives each count that the page showed, as [sent, total]. */
async function shownProgress(t) {
    const {page} = await openPage(t);
    await chooseFile(page, image(3000));
    await page.evaluate(() => {
        window.shown = [];
        const text = document.getElementById('progress-text');
        new MutationObserver(() => window.shown.push(text.textContent)).observe(text, {childList: true});
    });
    await connect(page);
    await waitForLog(page, 'Firmware transfer completed');
    const shown = (await page.evaluate(() => window.shown)).map((text) => text.match(/(\d+)\/(\d+) chunks/));
    return shown.filter(Boolean).map(([, sent, total]) => [Number(sent), Number(total)]);
}

check('HOST-03: shows progress', async (t) => {
    const shown = await shownProgress(t);
    assert.ok(shown.length > 2, `shown: ${shown}`);
    assert.ok(shown.every(([sent, total], i) => total === 12 && (i === 0 || sent > shown[i - 1][0])), `shown: ${shown}`);
});

check('HOST-03: progress reaches the total', async (t) => {
    assert.deepEqual((await shownProgress(t)).at(-1), [12, 12], 'progress stops too early');
});

check('HOST-03: reports an empty file', async (t) => {
    const {page} = await openPage(t);
    await chooseFile(page, image(0));
    await connect(page);

    await assertFailsOnce(page, 'The firmware file is empty.');
});

const MAX_IMAGE_SIZE = 2 * 1024 * 1024;
const NO_ANSWER =
    'The coaster did not answer. Turn it off, then turn it on again with the button held, and try again.';

check('HOST-06: refuses a file that is too large before sending anything', async (t) => {
    let messages = 0;
    const {page} = await openPage(t, {isLost: () => ++messages > 0});
    await chooseFile(page, Buffer.alloc(MAX_IMAGE_SIZE + 1));
    await connect(page);

    await assertFailsOnce(page, 'The firmware file is too large. The coaster has room for 2 MB.');
    assert.equal(messages, 0, 'something was sent to the coaster');
});

check('HOST-07: reports a coaster that does not answer', async (t) => {
    const {page} = await openPage(t, {isLost: () => true});
    await page.clock.install();
    await chooseFile(page, image(3000));
    await connect(page);
    await page.clock.runFor(1000);
    await page.getByText('Status: Uploading...').waitFor();
    await page.clock.runFor(8000);
    assert.equal(await page.getByText('Status: Uploading...').count(), 1, 'gave up too early');
    await page.clock.runFor(3000);

    await assertFailsOnce(page, NO_ANSWER);
});

check('HOST-07: reports a coaster that has stopped reading', async (t) => {
    const {page} = await openPage(t, {stopsReadingAtMessage: 5});
    await page.clock.install();
    await chooseFile(page, image(3000));
    await connect(page);
    await page.clock.runFor(1000);
    await page.getByText('3/12 chunks').waitFor();
    await page.clock.runFor(11_000);

    await assertFailsOnce(page, NO_ANSWER);
});

check('HOST-03: an upload can take longer than two minutes', async (t) => {
    const {page, flashAfterRestart} = await openPage(t);
    await chooseFile(page, image(3000));
    // The clock jumps ahead by an hour during the upload
    await page.evaluate(() => {
        const text = document.getElementById('progress-text');
        new MutationObserver(() => {
            const now = Date.now;
            window.jumped ??= Date.now = () => now() + 3_600_000;
        }).observe(text, {childList: true});
    });
    await connect(page);

    await page.getByText('Firmware transfer completed').or(page.getByText('Upload failed')).first().waitFor();
    assert.equal(await page.getByText('Upload failed').count(), 0, 'stopped an upload that was going well');
    assert.ok(await page.evaluate(() => Boolean(window.jumped)), 'the clock did not jump');
    assertStarts(await flashAfterRestart(), image(3000));
});

check('BOOT-12: installs firmware after the page was reloaded during an upload', async (t) => {
    let lost;
    const lostMessage = new Promise((resolve) => {
        lost = resolve;
    });
    const {page, flashAfterRestart} = await openPage(t, {
        isLost: (number) => {
            if (number === 5) {
                lost();
            }
            return number === 5;
        },
    });
    await chooseFile(page, image(3000));
    await connect(page);
    await lostMessage;

    await page.reload();
    await waitForLog(page, 'Firmware Loader Ready');
    await chooseFile(page, image(700));
    await connect(page);
    await waitForLog(page, 'Firmware transfer completed');
    assertStarts(await flashAfterRestart(), image(700));
});

check('HOST-03: carries on when a slow answer arrives', async (t) => {
    const {page, flashAfterRestart, releaseAnswer} = await openPage(t, {holdsAnswerToMessage: 5});
    await page.clock.install();
    await chooseFile(page, image(3000));
    await connect(page);
    await page.waitForFunction(() => document.getElementById('log').textContent.match(/Sent \d+ bytes/g)?.length === 5);
    await page.clock.runFor(8000);
    releaseAnswer();

    await waitForLog(page, 'Firmware transfer completed');
    await assertErrors(page, []);
    assertStarts(await flashAfterRestart(), image(3000));
});

// The messages of the coaster, as it sends them for chunks of 256 bytes
const READY = [0, 7, 130, 1, 129, 129, 25, 1, 0];
// HelloResp from a bootloader with version 0.0.0 and schema number 2
const HELLO_RESP = [0, 12, 130, 1, 129, 131, 130, 0, 128, 131, 0, 0, 0, 2];
const FIRST_REQUEST = [0, 5, 130, 2, 129, 129, 0];

for (const [name, replace, message] of [
    ['an impossible chunk size', [[READY, [0, 7, 130, 1, 129, 129, 25, 2, 0]]],
        'The coaster asked for chunks of 512 bytes. Only 1 to 256 bytes are supported.'],
    // Chunk 16,777,216. Its place in the image does not fit in 32 bits
    ['a very high chunk number', [[FIRST_REQUEST, [0, 9, 130, 2, 129, 129, 26, 1, 0, 0, 0]]],
        'Chunk request out of bounds'],
]) {
    check(`HOST-03: reports ${name}`, async (t) => {
        const {page} = await openPage(t, {replace});
        await chooseFile(page, image(3000));
        await connect(page);

        await assertFailsOnce(page, message);
    });
}

check('HOST-08: says that a newer page is needed', async (t) => {
    const {page} = await openPage(t, {
        // Schema number 3, then Goodbye for a reason that the page does not know
        replace: [[HELLO_RESP, [...HELLO_RESP.slice(0, -1), 3]], [READY, [0, 7, 130, 4, 129, 129, 130, 3, 128]]],
    });
    await chooseFile(page, image(3000));
    await connect(page);

    await assertFailsOnce(page, 'The coaster has a newer bootloader than this page knows. Reload the page, and try again.');
});

check('HOST-03: reports a failure to send', async (t) => {
    const {page} = await openPage(t, {failsToSendAtMessage: 5});
    await chooseFile(page, image(3000));
    await connect(page);

    await assertFailsOnce(page, 'The device has been lost.');
});

check('HOST-04: reports a rejected image', async (t) => {
    const {page, flashAfterRestart} = await openPage(t, {rejectsImage: true});
    await chooseFile(page, image(700));
    await connect(page);
    assertStarts(await flashAfterRestart(), OLD_FIRMWARE);

    // The page either reports an error or says that all is well
    await page.getByText('Upload failed:').or(page.getByText('Firmware transfer completed')).first().waitFor();
    assert.equal(await page.getByText('Firmware transfer completed').count(), 0, 'reported as a success');
    await assertFailsOnce(
        page, 'The coaster rejected the firmware because it arrived damaged. It keeps its old firmware.');
});

check('HOST-04: reports a coaster that is unplugged', async (t) => {
    const {page, flashAfterRestart} = await openPage(t, {unpluggedAtMessage: 5});
    await chooseFile(page, image(3000));
    await connect(page);

    await assertFailsOnce(page, 'The device has been lost.');
    assertStarts(await flashAfterRestart(), OLD_FIRMWARE);
});

/** Checks that the page offers to connect again without being asked to disconnect, and that the update then works. */
async function assertCanTryAgain(page, {flashAfterRestart, startAgain}, firmware) {
    await waitForLog(page, 'To try again, restart the coaster in update mode, then connect again');
    assert.ok(await page.locator('#connect-btn').isEnabled(), 'the page does not let the user connect again');
    assert.ok(await page.locator('#disconnect-btn').isDisabled(), 'the page offers to disconnect, but is not connected');
    assert.ok(await page.locator('#firmware-file').isEnabled(), 'the page does not let the user choose another file');
    await page.getByText('Status: Upload Failed').waitFor();

    await startAgain();
    // The firmware file is still loaded
    await connect(page);
    await waitForLog(page, 'Firmware transfer completed');
    assertStarts(await flashAfterRestart(), firmware);
}

check('HOST-03: can connect again after the coaster is unplugged', async (t) => {
    const {page, ...coaster} = await openPage(t, {unpluggedAtMessage: 5});
    await chooseFile(page, image(3000));
    await connect(page);
    await page.getByText('Status: Upload Failed').waitFor();

    await assertCanTryAgain(page, coaster, image(3000));
});

check('HOST-03: can connect again after a rejected image', async (t) => {
    const {page, ...coaster} = await openPage(t, {rejectsImage: true});
    await chooseFile(page, image(700));
    await connect(page);
    await page.getByText('Status: Upload Failed').waitFor();

    await assertCanTryAgain(page, coaster, image(700));
});

check('HOST-03: choosing Connect again while the port opens does not stop the upload', async (t) => {
    const {page, flashAfterRestart} = await openPage(t);
    await chooseFile(page, image(3000));
    await page.evaluate(async () => {
        const button = document.getElementById('connect-btn');
        let finishOpening;
        window.fakePort.opening = new Promise((resolve) => {
            finishOpening = resolve;
        });
        const pause = () => new Promise((resolve) => setTimeout(resolve, 50));
        button.click();
        await pause();
        button.click();
        await pause();
        finishOpening();
    });

    await page.getByText('Firmware transfer completed').or(page.getByText('Connection error')).first().waitFor();
    assert.equal(await page.getByText('Connection error').count(), 0, 'the second click stopped the first connection');
    assertStarts(await flashAfterRestart(), image(3000));
    assert.equal(await page.evaluate(() => window.fakePort.timesOpened), 1);
});

for (const [name, breakSerial] of [
    ['no port is chosen', () => {
        navigator.serial.requestPort = async () => {
            throw new DOMException('No port selected by the user.', 'NotFoundError');
        };
    }],
    ['the port does not open', () => {
        window.fakePort.opening = Promise.reject(new DOMException('Failed to open serial port.', 'NetworkError'));
    }],
    ['the browser has no Web Serial', () => {
        Object.defineProperty(navigator, 'serial', {value: undefined});
    }],
]) {
    check(`HOST-03: can choose Connect again if ${name}`, async (t) => {
        const {page} = await openPage(t);
        await chooseFile(page, image(700));
        await page.evaluate(breakSerial);
        await connect(page);

        await waitForLog(page, 'Connection error');
        await page.getByText('Status: Connection Failed').waitFor();
        await page.locator('#connect-btn:enabled').waitFor();
        assert.ok(await page.locator('#disconnect-btn').isDisabled());
    });
}

check('HOST-03: can disconnect from a coaster that has stopped reading', async (t) => {
    const {page} = await openPage(t, {stopsReadingAtMessage: 5});
    await chooseFile(page, image(3000));
    await connect(page);
    // The third chunk is sent in message 5
    await page.getByText('3/12 chunks', {exact: true}).waitFor();
    await page.click('#disconnect-btn');

    await page.getByText('Status: Disconnected').waitFor();
    assert.ok(await page.locator('#connect-btn').isEnabled(), 'the page does not let the user connect again');
    assert.equal(await page.getByText('To try again').count(), 0, 'advice for a failure, but the user chose to stop');
    await assertErrors(page, []);
});

check('HOST-03: can disconnect while waiting for the coaster', async (t) => {
    const {page} = await openPage(t, {ignoresMessage: 5});
    await chooseFile(page, image(3000));
    await connect(page);
    await page.waitForFunction(() => document.getElementById('log').textContent.match(/Sent \d+ bytes/g)?.length === 5);
    await page.click('#disconnect-btn');

    await page.getByText('Status: Disconnected').waitFor();
    await assertErrors(page, []);
});

/** Checks that the page has disconnected, and that nothing was added to the visible log or the status after that. */
async function assertStaysDisconnected(page) {
    assert.equal(await page.locator('#status').innerText(), 'Status: Disconnected');
    await assertErrors(page, []);
    assert.match(await page.locator('#log > div:visible').last().innerText(), /Device disconnected$/);
}

for (const [name, closingTakesMs] of [
    ['before the upload starts', 0],
    // The connection is still closing when the page would start the upload
    ['before the upload starts, if closing is slow', 300],
]) {
    check(`HOST-03: can disconnect ${name}`, async (t) => {
        const {page} = await openPage(t);
        await chooseFile(page, image(3000));
        await page.evaluate(async (closingTakesMs) => {
            const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
            const cancel = ReadableStreamDefaultReader.prototype.cancel;
            ReadableStreamDefaultReader.prototype.cancel = async function () {
                await pause(closingTakesMs);
                return cancel.call(this);
            };
            const button = document.getElementById('disconnect-btn');
            const enabled = new Promise((resolve) => {
                new MutationObserver(resolve).observe(button, {attributeFilter: ['disabled']});
            });
            document.getElementById('connect-btn').click();
            await enabled;
            button.click();
            // The page waits 100 ms before it starts the upload. This timer is set later and is longer, so it ends later
            await pause(200);
        }, closingTakesMs);

        await page.getByText('Status: Disconnected').waitFor();
        await assertStaysDisconnected(page);
    });
}

check('HOST-03: can disconnect while the web module loads', async (t) => {
    const {page} = await openPage(t);
    let release;
    const held = new Promise((resolve) => {
        release = resolve;
    });
    await page.route('**/pkg/*.wasm', async (route) => {
        await held;
        await route.continue();
    });
    await chooseFile(page, image(3000));
    const requested = page.waitForRequest('**/pkg/*.wasm');
    await connect(page);
    await requested;
    await page.click('#disconnect-btn');
    await page.getByText('Status: Disconnected').waitFor();
    release();

    // A debug message. The page goes on without a pause from here, until it would wait for the coaster
    await waitForLog(page, 'Rust logging initialized');
    await assertStaysDisconnected(page);
});

for (const [name, endFirstLoad] of [
    ['ends late', (route) => route.continue()],
    ['fails', (route) => route.abort()],
    ['never ends', () => {}],
]) {
    check(`HOST-03: can connect again while the web module loads, if the first load ${name}`, async (t) => {
        const {page, flashAfterRestart} = await openPage(t);
        let firstLoad;
        await page.route('**/pkg/*.wasm', async (route) => {
            if (firstLoad) {
                await route.continue();
            } else {
                firstLoad = route;
            }
        });
        // Large enough that the upload would still be running when the first load ends
        await chooseFile(page, image(32_000));
        const requested = page.waitForRequest('**/pkg/*.wasm');
        await connect(page);
        await requested;
        await page.click('#disconnect-btn');
        await page.locator('#connect-btn:enabled').waitFor();
        await connect(page);
        await page.waitForFunction(
            () => document.getElementById('log').textContent.match(/Starting firmware upload/g)?.length === 2);
        // Time for the second upload to start
        await page.waitForTimeout(100);
        await endFirstLoad(firstLoad);

        await waitForLog(page, 'Firmware transfer completed');
        await assertErrors(page, []);
        assertStarts(await flashAfterRestart(), image(32_000));
    });
}

check('HOST-03: a completed upload does not close the next connection', async (t) => {
    const {page} = await openPage(t);
    await chooseFile(page, image(700));
    await page.evaluate(() => {
        const button = (name) => document.getElementById(`${name}-btn`);
        const log = document.getElementById('log');
        // The page disconnects by itself 500 ms after this message
        const observer = new MutationObserver(async () => {
            if (!log.textContent.includes('Disconnecting from device...')) {
                return;
            }
            observer.disconnect();
            // The coaster has stopped, so nothing answers the next upload
            window.sendToCoaster = async () => {};
            button('disconnect').click();
            while (button('connect').disabled) {
                await new Promise((resolve) => setTimeout(resolve, 5));
            }
            button('connect').click();
            setTimeout(() => {
                window.waited = true;
            }, 700);
        });
        observer.observe(log, {childList: true});
    });
    await connect(page);

    await page.waitForFunction(() => window.waited);
    assert.equal(await page.locator('#status').innerText(), 'Status: Uploading...');
    assert.ok(await page.locator('#disconnect-btn').isEnabled(), 'the new connection was closed');
});

check('HOST-05: shows its own version and the latest firmware version', async (t) => {
    const {page} = await openPage(t);
    const footer = await page.locator('footer').innerText();
    assert.ok(footer.startsWith(`SmartCoaster Web Interface ${SITE_VERSION} |`), footer);
    assert.equal(await page.locator('#latest-version').innerText(), `Latest: ${RELEASE.version}`);
});
