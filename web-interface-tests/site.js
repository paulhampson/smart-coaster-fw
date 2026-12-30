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

// Serves the web page, with a made-up latest release in place of the one it was built with.

import {once} from 'node:events';
import {readFile} from 'node:fs/promises';
import {createServer} from 'node:http';
import path from 'node:path';

const TYPES = {'.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm'};

export async function serveSite(folder, release) {
    const firmware = {
        '/firmware/VERSION': `${release.version}\n`,
        [`/firmware/smartcoaster-application-${release.version}.bin`]: release.image,
    };
    const server = createServer(async (request, response) => {
        const {pathname} = new URL(request.url, 'http://localhost');
        const name = pathname === '/' ? '/index.html' : pathname;
        try {
            const body = name.startsWith('/firmware/')
                ? firmware[name]
                : await readFile(path.join(folder, name));
            if (body === undefined) {
                throw new Error('Not found');
            }
            response.setHeader('Content-Type', TYPES[path.extname(name)] ?? 'application/octet-stream');
            response.end(body);
        } catch {
            response.statusCode = 404;
            response.end();
        }
    });
    server.listen(0, '127.0.0.1');
    await once(server, 'listening');
    return server;
}
