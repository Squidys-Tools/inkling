import { runWorker, requiredFlag } from "@inkling/jobs/worker-process";
import { socketPort } from "@inkling/rpc-electron/socket-port";
import { createConnection } from "node:net";
import { serviceAddress, serviceToken } from "./address.ts";
import { greetService } from "./handshake.ts";

// The worker process of the Rust library service, which starts it. It joins over the service's
// own socket, and leaves when that closes.
const libraryDirectory = requiredFlag("--library-directory");
const socket = createConnection(serviceAddress(libraryDirectory));
const port = socketPort(socket);
await greetService(port, await serviceToken(libraryDirectory), "worker");
const stop = runWorker(port);
socket.once("close", stop);
if (socket.destroyed) stop();
