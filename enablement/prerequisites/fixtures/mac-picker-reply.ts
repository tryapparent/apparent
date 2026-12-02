import { spawn } from "node:child_process";
import { PickerProcess } from "../mac-picker.ts";

export function replyTransport(messages: string[], stderr = "") {
  const worker = `
process.stdout.write('{"type":"ready"}\\n');
const messages = ${JSON.stringify(messages)};
const diagnostic = ${JSON.stringify(stderr)};
const input = require('node:readline').createInterface({ input: process.stdin });
let sendReply;
input.on('line', line => {
  if (line === 'diagnostic-read') {
    sendReply();
    return;
  }
  const { id } = JSON.parse(line);
  const error = messages.shift();
  const reply = error === undefined ? { id, ok: true, value: 'ready' } : { id, ok: false, error };
  sendReply = () => process.stdout.write(JSON.stringify(reply) + '\\n');
  if (diagnostic) process.stderr.write(diagnostic);
  else sendReply();
});
`;
  return new PickerProcess(() => {
    const child = spawn(process.execPath, ["-e", worker], { stdio: "pipe" });
    if (stderr) {
      let diagnostic = "";
      child.stderr.setEncoding("utf8");
      child.stderr.on("data", (chunk: string) => {
        diagnostic += chunk;
        if (diagnostic !== stderr) return;
        diagnostic = "";
        child.stdin.write("diagnostic-read\n");
      });
    }
    return child;
  });
}
