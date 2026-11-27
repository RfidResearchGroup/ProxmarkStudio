/**
 * Helpers for direct Proxmark TCP endpoints (`tcp:host:port`).
 *
 * The embedded pm3 client already accepts this form, so the UI only needs to
 * validate what the user typed and normalise it before invoking the plugin.
 */

export const DEFAULT_TCP_PORT = 18888

export interface TcpEndpoint {
  host: string
  port: number
}

function stripScheme(value: string): string {
  return value.trim().replace(/^tcp:\/\//i, '').replace(/^tcp:/i, '')
}

function stripBrackets(value: string): string {
  return value.startsWith('[') && value.endsWith(']') ? value.slice(1, -1) : value
}

function isIPv6(value: string): boolean {
  try {
    // The URL parser validates IPv6 literals, including compressed forms.
    new URL(`http://[${value}]/`)
    return true
  } catch {
    return false
  }
}

export function isValidTcpHost(value: string): boolean {
  const host = stripBrackets(value.trim())
  if (!host || host.length > 253) return false
  if (/[\s/?#]/.test(host)) return false
  if (host.includes(':')) return isIPv6(host)
  return /^[A-Za-z0-9_](?:[A-Za-z0-9._-]*[A-Za-z0-9_])?$/.test(host)
}

export function parseTcpPort(value: string | number): number | null {
  const text = String(value).trim()
  if (!text) return DEFAULT_TCP_PORT
  if (!/^\d+$/.test(text)) return null
  const port = Number(text)
  return port >= 1 && port <= 65535 ? port : null
}

/**
 * Parses the two form fields. The host field also accepts a pasted
 * `tcp:host:port` / `host:port` value, in which case the embedded port wins.
 */
export function parseTcpEndpointInput(
  rawHost: string,
  rawPort: string | number,
): TcpEndpoint | null {
  let host = stripScheme(rawHost)
  let portText = String(rawPort).trim()

  const bracketed = host.match(/^\[([^\]]+)\](?::(\d+))?$/)
  if (bracketed) {
    host = bracketed[1]
    if (bracketed[2]) portText = bracketed[2]
  } else {
    const lastColon = host.lastIndexOf(':')
    if (lastColon > 0 && /^\d+$/.test(host.slice(lastColon + 1))) {
      const candidateHost = host.slice(0, lastColon)
      // Leave bare IPv6 literals (for example `fe80::1`) to the port field.
      if (!candidateHost.includes(':') || isIPv6(candidateHost)) {
        portText = host.slice(lastColon + 1)
        host = candidateHost
      }
    }
  }

  host = stripBrackets(host.trim())
  const port = parseTcpPort(portText)
  if (!host || port === null || !isValidTcpHost(host)) return null
  return { host, port }
}

export function formatTcpEndpoint(endpoint: TcpEndpoint): string {
  const host = endpoint.host.includes(':') ? `[${endpoint.host}]` : endpoint.host
  return `${host}:${endpoint.port}`
}

export function buildTcpEndpoint(endpoint: TcpEndpoint): string {
  return `tcp:${formatTcpEndpoint(endpoint)}`
}

export function parseTcpEndpointString(value: string): TcpEndpoint | null {
  const match = value.trim().match(/^tcp:(.+)$/i)
  if (!match) return null
  return parseTcpEndpointInput(match[1], DEFAULT_TCP_PORT)
}
