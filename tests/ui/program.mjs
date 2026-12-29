/** A small robot program that speaks the documented protocol of the WPILib extension "WebSockets Server": eight PWM motors, eight encoders, drives with the left stick */
import { createHash } from "node:crypto";
import { createServer } from "node:http";

export async function program() {
  const seen = { count: 0, enabled: false, volts: 0 };
  const sockets = new Set();
  const http = createServer();
  http.on("upgrade", (request, socket) => {
    sockets.add(socket);
    socket.on("error", () => {});
    const accept = createHash("sha1").update(`${request.headers["sec-websocket-key"]}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`).digest("base64");
    socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
    const send = (type, device, data) => {
      const text = Buffer.from(JSON.stringify({ type, device: String(device), data }));
      if (socket.writable) socket.write(Buffer.concat([Buffer.from([0x81, text.length]), text]));
    };
    for (let n = 0; n < 8; n++) {
      send("PWM", n + 1, { "<init": true, "<speed": 0 });
      send("Encoder", n, { "<init": true });
    }
    let rest = Buffer.alloc(0);
    socket.on("data", (data) => {
      rest = Buffer.concat([rest, data]);
      for (;;) {
        if (rest.length < 6) return;
        const short = rest[1] & 127;
        const head = short === 126 ? 4 : 2;
        const size = short === 126 ? rest.readUInt16BE(2) : short;
        if (rest.length < head + 4 + size) return;
        const mask = rest.subarray(head, head + 4);
        const text = Buffer.from(rest.subarray(head + 4, head + 4 + size).map((v, i) => v ^ mask[i % 4])).toString();
        const code = rest[0] & 15;
        rest = rest.subarray(head + 4 + size);
        if (code !== 1) continue;
        const m = JSON.parse(text);
        if (m.type === "Encoder" && m.device === "0") seen.count = m.data[">count"] ?? seen.count;
        if (m.type === "DriverStation" && ">enabled" in m.data) seen.enabled = m.data[">enabled"];
        if (m.type === "RoboRIO") seen.volts = m.data[">vin_voltage"] ?? seen.volts;
        if (m.type === "Joystick" && m.device === "0" && m.data[">axes"]) for (const n of [1, 3, 5, 7]) send("PWM", n, { "<speed": seen.enabled ? -m.data[">axes"][1] * 0.6 : 0 });
      }
    });
  });
  await new Promise((done) => http.listen(0, "127.0.0.1", done));
  return { seen, address: `127.0.0.1:${http.address().port}`, close: () => (sockets.forEach((x) => x.destroy()), http.close()) };
}
