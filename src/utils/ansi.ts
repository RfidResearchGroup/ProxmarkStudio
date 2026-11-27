/** Remove ANSI escape sequences emitted by the embedded Proxmark3 client. */
export function stripAnsi(value: string): string {
  return value
    .replace(/\x1b\][^\x07]*(?:\x07|\x1b\\)/g, '')
    .replace(/\x1b\[[0-9;?]*[@-~]/g, '')
    .replace(/\r(?!\n)/g, '\n')
}
