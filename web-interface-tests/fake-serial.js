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
// follows the Web Serial specification: a stream that is cancelled, closed or broken is gone from the port.
//
// coaster.js provides `window.sendToCoaster`, and calls `window.fakePort`.
{
    let incoming = null;

    const port = {
        readable: null,
        writable: null,

        async open({baudRate}) {
            if (!(baudRate > 0)) {
                throw new TypeError('A baud rate is required');
            }
            port.readable = new ReadableStream({
                start(controller) {
                    incoming = controller;
                },
                cancel() {
                    port.readable = null;
                },
            });
            port.writable = new WritableStream({
                write: (bytes) => window.sendToCoaster([...bytes]),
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
        },
    };

    window.fakePort = {
        receive(bytes) {
            if (port.readable) {
                incoming.enqueue(new Uint8Array(bytes));
            }
        },
        unplug() {
            port.readable = null;
            incoming.error(new DOMException('The device has been lost.', 'NetworkError'));
        },
    };

    Object.defineProperty(navigator, 'serial', {value: {requestPort: async () => port}});
}
