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

// Runs in the page before its own scripts, in place of the browser's Web Serial. Where the page depends on it, this
// follows the Web Serial specification: a stream that is cancelled, closed or broken is gone from the port, a port stays
// open, even if its device is lost, until it is closed, and aborting ends a write that is stuck.
//
// coaster.js provides `window.sendToCoaster`, and calls `window.fakePort`.
{
    let isOpen = false;
    let incoming = null;
    let outgoing = null;

    const port = {
        readable: null,
        writable: null,

        async open({baudRate}) {
            if (!(baudRate > 0)) {
                throw new TypeError('A baud rate is required');
            }
            if (isOpen) {
                throw new DOMException('The port is already open.', 'InvalidStateError');
            }
            isOpen = true;
            await window.fakePort.opening;
            window.fakePort.timesOpened += 1;
            port.readable = new ReadableStream({
                start(controller) {
                    incoming = controller;
                },
                cancel() {
                    port.readable = null;
                },
            });
            port.writable = new WritableStream({
                start(controller) {
                    outgoing = controller;
                },
                write: (bytes, {signal}) =>
                    Promise.race([
                        window.sendToCoaster([...bytes]),
                        new Promise((_, reject) => {
                            signal.addEventListener('abort', () => reject(signal.reason));
                        }),
                    ]),
                close() {
                    port.writable = null;
                },
                abort() {
                    port.writable = null;
                },
            });
        },

        async close() {
            await port.readable?.cancel();
            await port.writable?.abort();
            isOpen = false;
        },
    };

    window.fakePort = {
        timesOpened: 0,
        // A promise that holds back the opening of the port
        opening: null,
        receive(bytes) {
            if (port.readable) {
                incoming.enqueue(new Uint8Array(bytes));
            }
        },
        unplug() {
            const error = new DOMException('The device has been lost.', 'NetworkError');
            port.readable = null;
            port.writable = null;
            incoming.error(error);
            outgoing.error(error);
        },
    };

    Object.defineProperty(navigator, 'serial', {configurable: true, value: {requestPort: async () => port}});
}
