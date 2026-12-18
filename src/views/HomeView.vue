<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import {
  Bluetooth,
  BookOpen,
  Cable,
  Check,
  ChevronDown,
  FileText,
  Info,
  PlugZap,
  Radio,
  RefreshCw,
  ShieldCheck,
  SlidersHorizontal,
  Terminal,
  Unplug,
  Usb,
  Wifi,
  X,
  Zap,
} from 'lucide-vue-next'
import Modal from '@/components/Modal.vue'
import { useSettingsStore } from '@/stores/settings'
import { useConnectionStore } from '@/stores/connection'
import { usePlatformStore } from '@/stores/platform'
import { useToastStore } from '@/stores/toast'
import {
  openExternal,
  isAndroid,
  listBondedBleDevices,
  scanSppDevices,
  type BondedBleDevice,
  type SerialPortInfo,
} from '@/services/backend'
import {
  ensureBluetoothPermissions,
  getBluetoothState,
  scanForDevices,
  stopScanning,
  type BleDeviceInfo,
  type BleUartConfig,
} from '@/services/ble'
import { errorMessage, formatDuration } from '@/utils/format'
import { formatTcpEndpoint, parseTcpEndpointInput } from '@/utils/tcp'
import { APP_DOCUMENTATION } from '@/config/links'

type DeviceKind = 'usb' | 'spp' | 'ble'

interface UnifiedDevice {
  id: string
  kind: DeviceKind
  name: string
  detail: string
  meta: string
  port?: SerialPortInfo
  ble?: BleDeviceEntry
}

interface BleDeviceEntry extends BleDeviceInfo {
  lastSeen: number
}

const BLE_STALE_MS = 15000

const router = useRouter()
const settings = useSettingsStore()
const connection = useConnectionStore()
const platform = usePlatformStore()
const toast = useToastStore()

const selectedId = ref('')
const bleDevices = ref<BleDeviceEntry[]>([])
const discoveredSpp = ref<SerialPortInfo[]>([])
const bondedBle = ref<BondedBleDevice[]>([])
const scanning = ref(false)
const scanned = ref(false)
const refreshing = ref(false)
const advancedOpen = ref(false)
const rawOpen = ref(false)
const useCustomUart = ref(false)
const now = ref(Date.now())

const uart = reactive({
  service: settings.bleService,
  write: settings.bleRx,
  notify: settings.bleTx,
})

const tcpModalOpen = ref(false)
const tcpConnecting = ref(false)
const tcp = reactive({
  host: settings.tcpHost,
  port: String(settings.tcpPort),
})
const tcpRemember = ref(settings.tcpRemember)

let scanTimer: number | null = null
let clockTimer: number | null = null

const capabilities = computed(() => platform.info.capabilities)

// iOS exposes neither USB serial nor Bluetooth SPP, so the generic
// "plug in / pair" copy would advertise transports the platform cannot use.
const bleOnlyPlatform = computed(
  () => !capabilities.value.usbSerial && !capabilities.value.spp,
)
const devicesHint = computed(() =>
  settings.t(bleOnlyPlatform.value ? 'home.devicesHintBle' : 'home.devicesHint'),
)
const noDevicesHint = computed(() =>
  settings.t(bleOnlyPlatform.value ? 'home.noDevicesHintBle' : 'home.noDevicesHint'),
)

function isPm3Name(name: string): boolean {
  return /pm|proxmark/i.test(name)
}

function compareDevices(a: UnifiedDevice, b: UnifiedDevice): number {
  const pmA = isPm3Name(a.name) ? 1 : 0
  const pmB = isPm3Name(b.name) ? 1 : 0
  if (pmA !== pmB) return pmB - pmA
  const order: Record<DeviceKind, number> = { usb: 0, spp: 1, ble: 2 }
  if (order[a.kind] !== order[b.kind]) return order[a.kind] - order[b.kind]
  return a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' })
}

const allSppPorts = computed<SerialPortInfo[]>(() => {
  const ports = new Map<string, SerialPortInfo>()
  for (const port of connection.sppPorts) ports.set(port.path, port)
  for (const port of discoveredSpp.value) {
    if (!ports.has(port.path)) ports.set(port.path, port)
  }
  return [...ports.values()]
})

const unifiedDevices = computed<UnifiedDevice[]>(() => {
  const devices: UnifiedDevice[] = []
  if (capabilities.value.usbSerial) {
    for (const port of connection.usbPorts) {
      devices.push({
        id: `usb:${port.path}`,
        kind: 'usb',
        name: port.product || port.path,
        detail: [port.path, port.manufacturer].filter(Boolean).join(' · '),
        meta: '',
        port,
      })
    }
  }
  if (capabilities.value.spp) {
    for (const port of allSppPorts.value) {
      devices.push({
        id: `spp:${port.path}`,
        kind: 'spp',
        name: port.product || port.path,
        detail: port.path,
        meta:
          port.paired === false
            ? settings.t('home.unpaired')
            : settings.t('home.paired'),
        port,
      })
    }
  }
  if (capabilities.value.ble) {
    for (const bonded of bondedBle.value) {
      if (bleDevices.value.some((device) => device.address === bonded.address)) continue
      devices.push({
        id: `ble:${bonded.address}`,
        kind: 'ble',
        name: bonded.name,
        detail: bonded.address,
        meta: settings.t('home.paired'),
        ble: {
          address: bonded.address,
          name: bonded.name,
          rssi: 0,
          isConnected: false,
          isBonded: true,
          lastSeen: now.value,
        },
      })
    }
    for (const device of bleDevices.value) {
      const age = Math.max(0, Math.floor((now.value - device.lastSeen) / 1000))
      devices.push({
        id: `ble:${device.address}`,
        kind: 'ble',
        name: device.name,
        detail: device.address,
        meta:
          age > 2
            ? settings.t('home.bleLastSeen', { seconds: age })
            : settings.t('home.rssi', { rssi: device.rssi }),
        ble: device,
      })
    }
  }
  const unique = new Map<string, UnifiedDevice>()
  for (const device of devices) {
    const key =
      device.kind === 'usb'
        ? `usb:${device.port?.path ?? device.detail}`
        : `bt:${(device.detail || device.name).toUpperCase()}`
    const previous = unique.get(key)
    if (!previous || (device.kind === 'ble' && previous.kind === 'spp')) {
      unique.set(key, device)
    }
  }
  return [...unique.values()].sort(compareDevices)
})

const selectedDevice = computed(
  () => unifiedDevices.value.find((device) => device.id === selectedId.value) ?? null,
)

const selectedUsbPort = computed(() =>
  selectedDevice.value?.kind === 'usb' ? selectedDevice.value.port?.path ?? '' : '',
)

function kindLabel(kind: DeviceKind): string {
  if (kind === 'usb') return settings.t('home.deviceUsb')
  if (kind === 'spp') return settings.t('home.deviceSpp')
  return settings.t('home.deviceBle')
}

const isConnected = computed(() => connection.isConnected)
const connecting = computed(() => connection.status === 'connecting' && !connection.isConnected)
const disconnecting = computed(() => connection.disconnecting)

const tcpEndpoint = computed(() => parseTcpEndpointInput(tcp.host, tcp.port))
const tcpValid = computed(() => tcpEndpoint.value !== null)
const tcpSummary = computed(() => (tcpEndpoint.value ? formatTcpEndpoint(tcpEndpoint.value) : ''))
const tcpValidationMessage = computed(() => {
  if (!tcp.host.trim()) return ''
  return tcpEndpoint.value ? '' : settings.t('home.tcpInvalid')
})
const tcpModalError = computed(() =>
  connection.transport === 'tcp' ? connection.lastError : '',
)
const tcpConnectDisabled = computed(
  () => !tcpValid.value || connecting.value || disconnecting.value,
)

const selectedPortValid = computed(() => Boolean(selectedDevice.value))

const connectDisabled = computed(() => {
  if (connecting.value || disconnecting.value) return true
  return !selectedPortValid.value
})

const connectLabel = computed(() => {
  if (selectedDevice.value?.kind === 'ble') {
    return settings.t('home.connectTo', { name: selectedDevice.value.name })
  }
  return settings.t('home.connect')
})

const connectingTarget = computed(() => {
  if (tcpConnecting.value || connection.transport === 'tcp') {
    return connection.portLabel || tcpSummary.value
  }
  return selectedDevice.value?.name || connection.portLabel || tcpSummary.value
})
const connectingHint = computed(() => {
  if (tcpConnecting.value || connection.transport === 'tcp') {
    return settings.t('home.connectingTcpHint')
  }
  if (selectedDevice.value?.kind === 'spp') return settings.t('home.connectingSppHint')
  return settings.t('home.connectingHint')
})

const deviceRows = computed(() => {
  const device = connection.device
  if (!device) return []
  return [
    { label: settings.t('home.target'), value: device.target },
    { label: settings.t('home.firmware'), value: device.firmware },
    { label: settings.t('home.bootrom'), value: device.bootrom },
    { label: settings.t('home.hardware'), value: device.hardware || 'Proxmark3' },
    { label: 'MCU', value: device.mcu },
    { label: settings.t('home.protocol'), value: device.protocol },
  ].filter((row) => Boolean(row.value))
})

const clientVersion = computed(
  () => connection.clientVersion || connection.session?.version || connection.device?.client || '',
)

const sessionRows = computed(() => [
  {
    label: settings.t('home.clientVersion'),
    value: clientVersion.value || '—',
    mono: true,
  },
  {
    label: settings.t('home.transport'),
    value: isConnected.value ? settings.t(connection.transportKey) : '—',
  },
  {
    label: settings.t('home.port'),
    value: connection.portLabel || '—',
    mono: true,
  },
  {
    label: settings.t('home.session'),
    value: isConnected.value ? settings.t('common.connected') : settings.t('common.disconnected'),
  },
])

const uptime = computed(() => {
  if (!connection.connectedAt) return ''
  const seconds = Math.max(0, Math.floor((now.value - connection.connectedAt) / 1000))
  return formatDuration(seconds)
})

const bluetoothState = ref('Unknown')

function selectDevice(device: UnifiedDevice) {
  if (connecting.value || disconnecting.value) return
  selectedId.value = device.id
}

function syncSelection() {
  if (selectedId.value && unifiedDevices.value.some((device) => device.id === selectedId.value)) {
    return
  }
  selectedId.value = unifiedDevices.value[0]?.id ?? ''
}

async function connect() {
  const device = selectedDevice.value
  if (connectDisabled.value || !device) return
  connection.clearError()
  try {
    if (device.kind === 'usb') {
      await connection.connectUsb(device.port?.path ?? device.detail)
    } else if (device.kind === 'ble') {
      if (!device.ble) return
      const config: BleUartConfig | undefined = useCustomUart.value
        ? {
            serviceUuid: uart.service,
            writeUuid: uart.write,
            notifyUuid: uart.notify,
          }
        : undefined
      await connection.connectBle(device.ble, config)
    } else {
      await connection.connectSpp(device.port?.path ?? device.detail)
    }
  } catch {
    /* the store reports a toast and keeps lastError */
  }
}

async function connectTcp() {
  const endpoint = tcpEndpoint.value
  if (!endpoint || tcpConnectDisabled.value) return
  // Normalise what the user typed (for example a pasted `tcp:host:port`).
  tcp.host = endpoint.host
  tcp.port = String(endpoint.port)
  connection.clearError()
  tcpConnecting.value = true
  let connected = false
  try {
    await connection.connectTcp(endpoint.host, endpoint.port)
    settings.setTcpEndpoint(endpoint.host, endpoint.port, tcpRemember.value)
    connected = true
  } catch {
    /* the store reports a toast and keeps lastError */
  } finally {
    tcpConnecting.value = false
    if (connected) tcpModalOpen.value = false
  }
}

function toggleTcpRemember() {
  tcpRemember.value = !tcpRemember.value
  settings.setTcpRemember(tcpRemember.value)
  const endpoint = tcpEndpoint.value
  if (tcpRemember.value && endpoint) {
    settings.setTcpEndpoint(endpoint.host, endpoint.port, true)
  }
}

async function disconnect() {
  await connection.disconnect()
}

function openTerminal() {
  if (!isConnected.value) {
    toast.warning(settings.t('terminal.connectFirst'), settings.t('terminal.connectFirstBody'))
    return
  }
  void router.push('/terminal')
}

function openFlashPage(port?: string) {
  const target = port?.trim()
  void router.push(target ? { name: 'flash', query: { port: target } } : { name: 'flash' })
}

async function scanDevices() {
  if (scanning.value) {
    await stopScanning()
    scanning.value = false
    if (scanTimer) window.clearTimeout(scanTimer)
    scanTimer = null
    return
  }
  refreshing.value = true
  try {
    if (isAndroid) await ensureBluetoothPermissions().catch(() => {})
    await connection.refreshPorts()
    if (isAndroid && capabilities.value.ble) {
      bondedBle.value = await listBondedBleDevices().catch(() => [])
    }
    syncSelection()
  } finally {
    refreshing.value = false
  }

  const sppPromise =
    isAndroid && capabilities.value.spp ? scanSppDevices().catch(() => []) : Promise.resolve([])
  if (capabilities.value.ble) {
    await startBleScan()
  } else if (capabilities.value.spp) {
    scanning.value = true
  }

  if (isAndroid && capabilities.value.spp) {
    const devices = await sppPromise
    discoveredSpp.value = devices.map((device) => ({
      path: device.address,
      kind: 'bluetooth' as const,
      manufacturer: null,
      product: device.name,
      serialNumber: null,
      vid: null,
      pid: null,
      paired: device.paired,
    }))
    syncSelection()
    if (!capabilities.value.ble) scanning.value = false
  }
}

async function startBleScan() {
  if (scanning.value) return
  scanning.value = true
  scanned.value = false
  try {
    bluetoothState.value = await getBluetoothState()
    void scanForDevices((devices) => {
      const seenAt = Date.now()
      const observed = new Set(devices.map((device) => device.address))
      for (const device of devices) {
        const existing = bleDevices.value.find((entry) => entry.address === device.address)
        if (existing) {
          Object.assign(existing, device, { lastSeen: seenAt })
        } else {
          bleDevices.value.push({ ...device, lastSeen: seenAt })
        }
      }
      bleDevices.value = bleDevices.value
        .filter(
          (device) => observed.has(device.address) || seenAt - device.lastSeen <= BLE_STALE_MS,
        )
        .sort((a, b) => {
          const pmA = isPm3Name(a.name) ? 1 : 0
          const pmB = isPm3Name(b.name) ? 1 : 0
          if (pmA !== pmB) return pmB - pmA
          return a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' })
        })
      scanned.value = true
      syncSelection()
    }, 12000).catch((error) => {
      scanning.value = false
      const message = errorMessage(error)
      toast.error(
        settings.t('common.error'),
        message === 'BLE_PERMISSION_DENIED' ? settings.t('home.blePermission') : message,
      )
    })
    scanTimer = window.setTimeout(() => {
      scanning.value = false
      scanned.value = true
      void stopScanning()
    }, 12200)
  } catch (error) {
    scanning.value = false
    toast.error(settings.t('common.error'), errorMessage(error))
  }
}

function signalBars(rssi: number) {
  if (rssi >= -55) return 4
  if (rssi >= -68) return 3
  if (rssi >= -80) return 2
  return 1
}

function openDocs() {
  void openExternal(APP_DOCUMENTATION)
}

watch(
  unifiedDevices,
  () => syncSelection(),
  { deep: true },
)

watch(
  () => settings.bleService,
  (value) => {
    uart.service = value
  },
)
watch(
  () => settings.bleRx,
  (value) => {
    uart.write = value
  },
)
watch(
  () => settings.bleTx,
  (value) => {
    uart.notify = value
  },
)

onMounted(async () => {
  await platform.init()
  if (isAndroid) await ensureBluetoothPermissions().catch(() => {})
  if (capabilities.value.usbSerial || capabilities.value.spp) await connection.refreshPorts()
  if (isAndroid && capabilities.value.ble) {
    bondedBle.value = await listBondedBleDevices().catch(() => [])
  }
  syncSelection()
  clockTimer = window.setInterval(() => {
    now.value = Date.now()
    const cutoff = now.value - BLE_STALE_MS
    if (bleDevices.value.some((device) => device.lastSeen < cutoff)) {
      bleDevices.value = bleDevices.value.filter((device) => device.lastSeen >= cutoff)
      syncSelection()
    }
  }, 5000)
  if (capabilities.value.ble) {
    void getBluetoothState().then((state) => {
      bluetoothState.value = state
    })
  }
})

onUnmounted(() => {
  if (scanTimer) window.clearTimeout(scanTimer)
  if (clockTimer) window.clearInterval(clockTimer)
  if (scanning.value) void stopScanning()
})
</script>

<template>
  <div class="page home">
    <header class="page-head">
      <div>
        <h1 class="page-title">{{ settings.t('home.title') }}</h1>
        <p class="page-subtitle">{{ settings.t('home.subtitle') }}</p>
      </div>
      <div class="head-actions">
        <button class="btn btn--ghost btn--sm" @click="openDocs">
          <BookOpen :size="14" />
          {{ settings.t('home.documentation') }}
        </button>
      </div>
    </header>

    <section v-if="!isConnected" class="panel connect-panel">
      <div v-if="disconnecting" class="connect-loading">
        <div class="connect-loading__card">
          <span class="spinner" />
          <strong>{{ settings.t('home.disconnectingTitle') }}</strong>
          <p>{{ settings.t('home.disconnectingHint') }}</p>
          <span class="connect-loading__target mono">{{ connection.portLabel }}</span>
        </div>
      </div>

      <header class="connect-panel__head">
        <div>
          <h2 class="connect-panel__title">{{ settings.t('home.devicesTitle') }}</h2>
          <p class="connect-panel__hint">{{ devicesHint }}</p>
        </div>
        <button
          class="btn btn--sm"
          :class="scanning ? 'btn--outline' : 'btn--ghost'"
          @click="scanDevices"
        >
          <RefreshCw v-if="!scanning" :size="13" :class="{ spinning: refreshing }" />
          <span v-else class="spinner spinner--sm" />
          {{
            scanning
              ? settings.t('home.stopScan')
              : refreshing
                ? settings.t('home.scanning')
                : settings.t('home.scanDevices')
          }}
        </button>
      </header>

      <div class="connect-panel__body">
        <div v-if="connection.status === 'error' && connection.lastError" class="error-banner">
          <Info :size="14" />
          <span>{{ connection.lastError }}</span>
          <button class="error-banner__close" @click="connection.clearError()">
            <X :size="13" />
          </button>
        </div>

        <div v-if="unifiedDevices.length" class="device-list">
          <button
            v-for="device in unifiedDevices"
            :key="device.id"
            class="device-option"
            :class="{ 'device-option--selected': selectedId === device.id }"
            @click="selectDevice(device)"
          >
            <span class="device-option__icon">
              <Usb v-if="device.kind === 'usb'" :size="15" />
              <Bluetooth v-else-if="device.kind === 'spp'" :size="15" />
              <Radio v-else :size="15" />
            </span>
            <span class="device-option__main">
              <strong>
                {{ device.name }}
                <span class="device-kind">{{ kindLabel(device.kind) }}</span>
              </strong>
              <span class="mono">{{ device.detail }}</span>
            </span>
            <span class="device-option__meta">
              <span v-if="device.kind === 'ble' && device.ble" class="signal" :title="device.meta">
                <i
                  v-for="bar in 4"
                  :key="bar"
                  class="signal__bar"
                  :class="{ 'signal__bar--on': bar <= signalBars(device.ble.rssi) }"
                  :style="{ height: `${4 + bar * 2}px` }"
                />
              </span>
              <span v-if="device.meta" class="device-option__meta-text mono">{{ device.meta }}</span>
            </span>
            <span
              class="device-option__check"
              :class="{ 'device-option__check--on': selectedId === device.id }"
            >
              <Check :size="11" />
            </span>
          </button>
        </div>
        <div v-else class="mini-empty">
          <Cable :size="18" />
          <div>
            <strong>{{ settings.t('home.noDevices') }}</strong>
            <p>{{ noDevicesHint }}</p>
          </div>
        </div>

        <div class="tcp-card">
          <button class="advanced__toggle" type="button" @click="tcpModalOpen = true">
            <Wifi :size="13" />
            <span>{{ settings.t('home.tcpTitle') }}</span>
            <span class="tcp-card__summary mono">
              {{ tcpSummary || settings.t('home.tcpNotConfigured') }}
            </span>
            <SlidersHorizontal :size="13" class="tcp-card__edit" />
          </button>
        </div>

        <div v-if="capabilities.ble" class="advanced">
          <button class="advanced__toggle" @click="advancedOpen = !advancedOpen">
            <SlidersHorizontal :size="13" />
            <span>{{ settings.t('home.bleAdvanced') }}</span>
            <ChevronDown :size="13" :class="{ rotated: advancedOpen }" />
          </button>
          <div v-if="advancedOpen" class="advanced__body">
            <div class="setting-line">
              <div>
                <strong>{{ settings.t('home.bleAuto') }}</strong>
                <span>{{ settings.t('home.bleBridgeNote') }}</span>
              </div>
              <button
                class="switch"
                :class="{ 'switch--on': useCustomUart }"
                role="switch"
                :aria-checked="useCustomUart"
                @click="useCustomUart = !useCustomUart"
              />
            </div>
            <div v-if="useCustomUart" class="uuid-grid">
              <label class="field">
                <span class="field-label">{{ settings.t('home.bleService') }}</span>
                <input v-model="uart.service" class="input input--mono" spellcheck="false" />
              </label>
              <label class="field">
                <span class="field-label">{{ settings.t('home.bleRx') }}</span>
                <input v-model="uart.write" class="input input--mono" spellcheck="false" />
              </label>
              <label class="field">
                <span class="field-label">{{ settings.t('home.bleTx') }}</span>
                <input v-model="uart.notify" class="input input--mono" spellcheck="false" />
              </label>
            </div>
            <div class="bridge-note mono">
              <Radio :size="11" />
              {{ bluetoothState }} · {{ settings.t('home.bleBridge') }}
            </div>
          </div>
        </div>
      </div>

      <footer class="connect-panel__foot">
        <span class="connect-panel__note">
          <ShieldCheck :size="13" />
          {{ settings.t('home.connectNote') }}
        </span>
        <div class="connect-panel__actions">
          <button
            v-if="selectedUsbPort"
            class="btn btn--outline"
            :disabled="connecting || disconnecting"
            @click="openFlashPage(selectedUsbPort)"
          >
            <Zap :size="14" />
            {{ settings.t('home.flashFirmware') }}
          </button>
          <button class="btn btn--primary" :disabled="connectDisabled" @click="connect">
            <span v-if="connecting" class="spinner spinner--sm" />
            <PlugZap v-else :size="14" />
            {{ connecting ? settings.t('common.connecting') : connectLabel }}
          </button>
        </div>
      </footer>

      <div v-if="connecting" class="connect-loading">
        <div class="connect-loading__card">
          <span class="spinner" />
          <strong>{{ settings.t('home.connectingTitle') }}</strong>
          <p>{{ connectingHint }}</p>
          <span class="connect-loading__target mono">{{ connectingTarget }}</span>
        </div>
      </div>
    </section>

    <section v-else class="panel session-detail">
      <div class="session-detail__head">
        <div class="session-summary">
          <span class="status-dot status-dot--online" />
          <strong class="session-summary__state">{{ settings.t('home.statusOnline') }}</strong>
          <span class="session-summary__meta mono truncate">{{ connection.portLabel }}</span>
          <span class="session-summary__dot" />
          <span class="session-summary__meta">{{ settings.t(connection.transportKey) }}</span>
          <template v-if="uptime">
            <span class="session-summary__dot" />
            <span class="session-summary__meta">{{ uptime }}</span>
          </template>
        </div>

        <div class="session-detail__actions">
          <button
            v-if="connection.device?.raw"
            class="btn btn--ghost btn--sm"
            :title="settings.t('home.rawOutput')"
            @click="rawOpen = true"
          >
            <FileText :size="12" />
            RAW
          </button>
          <button
            class="btn btn--ghost btn--sm"
            :disabled="connection.probing"
            @click="connection.probeDevice()"
          >
            <RefreshCw :size="12" :class="{ spinning: connection.probing }" />
            {{ settings.t('home.probeAgain') }}
          </button>
          <button class="btn btn--outline btn--sm" @click="openFlashPage()">
            <Zap :size="13" />
            {{ settings.t('home.flashFirmware') }}
          </button>
          <button class="btn btn--outline btn--sm" :disabled="disconnecting" @click="disconnect">
            <span v-if="disconnecting" class="spinner spinner--sm" />
            <Unplug v-else :size="13" />
            {{ disconnecting ? settings.t('home.disconnecting') : settings.t('home.disconnect') }}
          </button>
          <button class="btn btn--primary btn--sm" @click="openTerminal">
            <Terminal :size="13" />
            {{ settings.t('home.terminal') }}
          </button>
        </div>
      </div>

      <div class="session-detail__grid">
        <div class="detail-column">
          <span class="detail-kicker">{{ settings.t('home.deviceInfo') }}</span>
          <div v-if="connection.probing && !deviceRows.length" class="info-skeleton">
            <div v-for="index in 4" :key="index" class="skeleton info-skeleton__row" />
          </div>
          <div v-else-if="deviceRows.length" class="info-table">
            <div v-for="row in deviceRows" :key="row.label" class="info-row">
              <span>{{ row.label }}</span>
              <strong>{{ row.value }}</strong>
            </div>
          </div>
          <div v-else class="detail-empty">
            <span>{{ settings.t('home.noDeviceInfo') }}</span>
            <span v-if="connection.lastError" class="mono">{{ connection.lastError }}</span>
          </div>
        </div>

        <div class="detail-column">
          <span class="detail-kicker">{{ settings.t('home.clientInfo') }}</span>
          <div class="info-table">
            <div v-for="row in sessionRows" :key="row.label" class="info-row">
              <span>{{ row.label }}</span>
              <strong :class="{ mono: row.mono }">{{ row.value }}</strong>
            </div>
          </div>
        </div>
      </div>

      <Modal
        :open="rawOpen"
        :title="settings.t('home.rawOutput')"
        wide
        @close="rawOpen = false"
      >
        <pre class="raw-output raw-output--modal">{{ connection.device?.raw }}</pre>
      </Modal>
    </section>

    <Modal
      :open="tcpModalOpen"
      :title="settings.t('home.tcpTitle')"
      :subtitle="settings.t('home.tcpHint')"
      @close="tcpModalOpen = false"
    >
      <div class="tcp-form">
        <div class="tcp-form__grid">
          <label class="field">
            <span class="field-label">{{ settings.t('home.tcpHost') }}</span>
            <input
              v-model="tcp.host"
              class="input input--mono"
              type="text"
              spellcheck="false"
              autocomplete="off"
              placeholder="Proxmark5.local"
              @keyup.enter="connectTcp"
            />
          </label>
          <label class="field">
            <span class="field-label">{{ settings.t('home.tcpPort') }}</span>
            <input
              v-model="tcp.port"
              class="input input--mono"
              type="text"
              inputmode="numeric"
              spellcheck="false"
              autocomplete="off"
              placeholder="18888"
              @keyup.enter="connectTcp"
            />
          </label>
        </div>
        <p v-if="tcpValidationMessage" class="tcp-form__error">{{ tcpValidationMessage }}</p>
        <p v-else-if="tcpModalError" class="tcp-form__error">{{ tcpModalError }}</p>
        <p v-else class="tcp-form__note">{{ settings.t('home.tcpNote') }}</p>
        <div class="tcp-form__remember">
          <button
            class="switch"
            :class="{ 'switch--on': tcpRemember }"
            role="switch"
            :aria-checked="tcpRemember"
            :aria-label="settings.t('home.tcpRemember')"
            @click="toggleTcpRemember"
          />
          <span>{{ settings.t('home.tcpRemember') }}</span>
        </div>
      </div>
      <template #foot>
        <button class="btn btn--ghost" @click="tcpModalOpen = false">
          {{ settings.t('common.cancel') }}
        </button>
        <button class="btn btn--primary" :disabled="tcpConnectDisabled" @click="connectTcp">
          <span v-if="tcpConnecting" class="spinner spinner--sm" />
          <Wifi v-else :size="14" />
          {{ tcpConnecting ? settings.t('home.tcpConnecting') : settings.t('home.tcpConnect') }}
        </button>
      </template>
    </Modal>
  </div>
</template>
<style scoped>
.home {
  padding-bottom: 32px;
}

/* ---------------------------------------------------------- connect card */

.connect-panel {
  overflow: hidden;
}

.connect-panel__head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  padding: 14px 16px;
}

.connect-panel__title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text);
}

.connect-panel__hint {
  margin-top: 2px;
  font-size: 12px;
  color: var(--muted);
}

.device-list {
  display: flex;
  flex-direction: column;
  border-top: 1px solid var(--border);
}

.device-option {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 8px 16px;
  border-bottom: 1px solid var(--border);
  text-align: left;
  transition: background var(--transition);
}

.device-option:last-child {
  border-bottom: 0;
}

.device-option:hover {
  background: var(--panel-hover);
}

.device-option--selected {
  background: var(--panel-strong);
}

.device-option__icon {
  display: grid;
  place-items: center;
  width: 27px;
  height: 27px;
  flex: none;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--muted);
}

.device-option--selected .device-option__icon {
  color: var(--accent);
  border-color: var(--border-accent);
}

.device-option__main {
  display: flex;
  flex-direction: column;
  gap: 1px;
  flex: 1;
  min-width: 0;
}

.device-option__main strong {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.device-option__main .mono {
  font-size: 11px;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.device-kind {
  padding: 0 4px;
  border: 1px solid var(--border);
  border-radius: var(--radius-xs);
  font-family: var(--font-mono);
  font-size: 9.5px;
  font-weight: 500;
  line-height: 15px;
  color: var(--faint);
  flex: none;
}

.device-option__meta {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: none;
  color: var(--muted);
}

.device-option__meta-text {
  font-size: 11px;
}

.signal {
  display: flex;
  align-items: flex-end;
  gap: 2px;
  height: 12px;
}

.signal__bar {
  width: 2px;
  border-radius: 1px;
  background: var(--border-strong);
}

.signal__bar--on {
  background: var(--muted);
}

.device-option__check {
  display: grid;
  place-items: center;
  width: 16px;
  height: 16px;
  flex: none;
  border: 1px solid var(--border-strong);
  border-radius: 50%;
  color: transparent;
}

.device-option__check--on {
  border-color: var(--accent);
  background: var(--accent);
  color: var(--accent-contrast);
}

.mini-empty {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 16px;
  border-top: 1px solid var(--border);
  color: var(--muted);
}

.mini-empty svg {
  margin-top: 1px;
  flex: none;
}

.mini-empty strong {
  display: block;
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text-soft);
}

.mini-empty p {
  margin-top: 2px;
  font-size: 11.5px;
  line-height: 1.5;
}

.tcp-card,
.advanced {
  border-top: 1px solid var(--border);
}

.advanced__toggle {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  padding: 9px 16px;
  color: var(--muted);
  font-size: 12.5px;
  text-align: left;
}

.advanced__toggle:hover {
  background: var(--panel-hover);
  color: var(--text-soft);
}

.advanced__toggle svg:last-child {
  margin-left: auto;
  transition: transform var(--transition);
}

.advanced__toggle svg.rotated {
  transform: rotate(180deg);
}

.tcp-card__summary {
  margin-left: auto;
  font-size: 11px;
  color: var(--faint);
}

.tcp-card__edit {
  flex: none;
}

.advanced__body {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 2px 16px 14px;
}

.setting-line {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
}

.setting-line strong {
  display: block;
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text-soft);
}

.setting-line span {
  display: block;
  margin-top: 2px;
  font-size: 11.5px;
  line-height: 1.5;
  color: var(--muted);
}

.uuid-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
}

.bridge-note {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 8px;
  border-radius: var(--radius-xs);
  background: var(--panel-inset);
  font-size: 11px;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.connect-panel__foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 12px 16px;
  border-top: 1px solid var(--border);
  background: var(--panel-inset);
}

.connect-panel__note {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  max-width: 330px;
  font-size: 11.5px;
  line-height: 1.5;
  color: var(--muted);
}

.connect-panel__note svg {
  margin-top: 1px;
  flex: none;
}

.connect-panel__actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: none;
}

/* ---------------------------------------------------------- overlays */

.connect-loading {
  position: absolute;
  inset: 0;
  z-index: 4;
  display: grid;
  place-items: center;
  padding: 16px;
  background: rgba(0, 0, 0, 0.55);
}

.connect-loading__card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  max-width: 300px;
  padding: 16px 20px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--panel-solid);
  text-align: center;
}

.connect-loading__card strong {
  font-size: 13px;
  font-weight: 600;
  color: var(--text);
}

.connect-loading__card p {
  font-size: 12px;
  line-height: 1.5;
  color: var(--muted);
}

.connect-loading__target {
  font-size: 11px;
  color: var(--faint);
  word-break: break-all;
}

/* ---------------------------------------------------------- error banner */

.error-banner {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  margin: 0 16px 12px;
  padding: 8px 9px;
  border: 1px solid rgba(224, 108, 117, 0.35);
  border-radius: var(--radius-sm);
  background: var(--danger-dim);
  color: var(--danger);
  font-size: 12px;
  line-height: 1.45;
}

.error-banner svg {
  margin-top: 1px;
  flex: none;
}

.error-banner span {
  flex: 1;
  word-break: break-word;
}

.error-banner__close {
  flex: none;
  color: inherit;
  opacity: 0.7;
}

.error-banner__close:hover {
  opacity: 1;
}

/* ---------------------------------------------------------- session detail */

.session-detail {
  padding: 16px;
}

.session-detail__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 10px 16px;
  padding-bottom: 12px;
  border-bottom: 1px solid var(--border);
}

.session-summary {
  display: flex;
  align-items: center;
  flex-wrap: nowrap;
  gap: 7px;
  min-width: 0;
}

.session-summary__state {
  flex: none;
  font-size: 13px;
  font-weight: 600;
  color: var(--text);
}

.session-summary__meta {
  flex: none;
  font-size: 12px;
  color: var(--muted);
  white-space: nowrap;
}

/* The port label is the only part allowed to shrink, so narrow phones keep
   the status, transport and uptime on one line. */
.session-summary__meta.truncate {
  flex: 0 1 auto;
  min-width: 56px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.session-summary__dot {
  width: 2px;
  height: 2px;
  border-radius: 50%;
  background: var(--faint);
  flex: none;
}

.session-detail__actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}

.session-detail__grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 24px;
  margin-top: 14px;
}

.detail-column {
  min-width: 0;
}

.detail-kicker {
  font-size: 11px;
  font-weight: 500;
  color: var(--muted);
}

.info-table {
  margin-top: 4px;
}

.info-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 14px;
  padding: 6px 0;
  border-bottom: 1px solid var(--border);
  font-size: 12px;
}

.info-row:last-child {
  border-bottom: 0;
}

.info-row span {
  color: var(--muted);
  flex: none;
}

.info-row strong {
  font-weight: 500;
  color: var(--text-soft);
  text-align: right;
  word-break: break-word;
}

.info-row strong.mono {
  font-size: 11.5px;
}

.info-skeleton {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-top: 8px;
}

.info-skeleton__row {
  height: 22px;
}

.detail-empty {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 10px 0;
  font-size: 12px;
  color: var(--muted);
}

.raw-output {
  margin: 0;
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--panel-inset);
  color: var(--text-soft);
  font-family: var(--font-mono);
  font-size: 11.5px;
  line-height: 1.6;
  white-space: pre-wrap;
  word-break: break-word;
  overflow: auto;
  max-height: 50vh;
}

/* ---------------------------------------------------------- tcp modal */

.tcp-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.tcp-form__grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 104px;
  gap: 10px;
}

.tcp-form__error {
  font-size: 12px;
  color: var(--danger);
}

.tcp-form__note {
  font-size: 11.5px;
  line-height: 1.5;
  color: var(--muted);
}

.tcp-form__remember {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12.5px;
  color: var(--text-soft);
}

.spinning {
  animation: spin 0.9s linear infinite;
}

@media (max-width: 760px) {
  .session-detail__head {
    align-items: flex-start;
    flex-direction: column;
  }

  /* Let the summary take the card width so the port label can shrink instead
     of pushing the transport and uptime past the edge. */
  .session-summary {
    width: 100%;
  }

  /* Slightly denser session card so it fits a 6.3-inch phone without the
     bottom rows sliding under the tab bar. */
  .session-detail {
    padding: 12px;
  }

  .session-detail__head {
    padding-bottom: 8px;
  }

  .session-detail__grid {
    margin-top: 10px;
  }

  .info-row {
    padding: 5px 0;
  }

  .session-detail__actions {
    width: 100%;
  }

  .session-detail__grid {
    grid-template-columns: minmax(0, 1fr);
    gap: 18px;
  }

  .connect-panel__foot {
    flex-direction: column;
    align-items: stretch;
  }

  .connect-panel__note {
    max-width: none;
  }

  .connect-panel__actions {
    justify-content: flex-end;
  }

  .uuid-grid {
    grid-template-columns: minmax(0, 1fr);
  }
}

/*
 * Mobile shell layout: the connect panel has to share the viewport with the
 * fixed header and tab bar. Let the panel shrink to the space that is left
 * and scroll the device list inside it, so a long scan result can never push
 * the footer (Flash firmware / Connect) below the visible area.
 */
@media (max-width: 860px) {
  .home {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
    padding-bottom: 12px;
  }

  .home > .page-head {
    flex: none;
  }

  .connect-panel {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }

  .connect-panel__head,
  .connect-panel__foot {
    flex: none;
  }

  .connect-panel__body {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    -webkit-overflow-scrolling: touch;
  }

  .connect-panel__body > .error-banner,
  .connect-panel__body > .tcp-card,
  .connect-panel__body > .advanced,
  .connect-panel__body > .mini-empty {
    flex: none;
  }

  .connect-panel__body > .device-list {
    flex: 1 1 0;
    min-height: 120px;
    overflow-y: auto;
    overscroll-behavior: contain;
    -webkit-overflow-scrolling: touch;
    touch-action: pan-y;
  }
}

/* Landscape phones have little vertical room: drop the page heading and the
   explanatory note, keep the action row compact and let the list keep a
   usable minimum height instead of pushing the footer out of the panel. */
@media (max-width: 860px) and (max-height: 520px) {
  .home {
    padding-top: 10px;
    padding-bottom: 8px;
  }

  .home > .page-head {
    display: none;
  }

  .connect-panel__head {
    padding: 8px 16px;
  }

  .connect-panel__hint {
    display: none;
  }

  .connect-panel__foot {
    flex-direction: row;
    align-items: center;
    justify-content: flex-end;
    gap: 12px;
    padding: 8px 16px;
  }

  .connect-panel__note {
    display: none;
  }

  .connect-panel__body > .device-list {
    min-height: 48px;
  }
}
</style>
