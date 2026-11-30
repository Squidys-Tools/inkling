import { createServer } from "node:net";
import { connect } from "node:tls";

/** The first bytes a real TLS client sends, asking for `servername` (none when omitted). */
export function captureClientHello(servername?: string) {
  return new Promise<Buffer>((resolve, reject) => {
    const server = createServer((socket) => {
      socket.once("data", (chunk) => {
        socket.destroy();
        server.close();
        resolve(chunk);
      });
    });
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      if (!address || typeof address === "string") return reject(new Error("no port"));
      connect({ host: "127.0.0.1", port: address.port, servername, rejectUnauthorized: false })
        .on("error", () => {})
        .setTimeout(5_000);
    });
  });
}
