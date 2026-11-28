<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  AlertTriangle,
  ArrowLeft,
  Check,
  Download,
  ExternalLink,
  HardDriveDownload,
  Info,
  RefreshCw,
  RotateCw,
  ShieldAlert,
  ShieldCheck,
  Terminal,
  Usb,
  Zap,
} from 'lucide-vue-next'
import Modal from '@/components/Modal.vue'
import { useConnectionStore } from '@/stores/connection'
import { useFirmwareStore } from '@/stores/firmware'
import { usePlatformStore } from '@/stores/platform'
import { useSettingsStore } from '@/stores/settings'
import { useToastStore } from '@/stores/toast'
import {
  isTauri,
  listSerialPorts,
  openExternal,
  type FirmwareImage,
} from '@/services/backend'
import { formatBytes, formatDate, shortPath } from '@/utils/format'

const route = useRoute()
const router = useRouter()
const settings = useSettingsStore()
const platform = usePlatformStore()
const connection = useConnectionStore()
const firmware = useFirmwareStore()
const toast = useToastStore()

const selectedImage = ref('')
const imageTouched = ref(false)
const bootromEnabled = ref(false)
const confirmOpen = ref(false)
const flashStarted = ref(false)
const flashPort = ref('')
const reconnectBusy = ref(false)
const reconnectError = ref('')
const logEl = ref<HTMLElement | null>(null)

const isDesktop = computed(() => platform.info.family === 'desktop')

// A serial port can be handed over by the home page, so flashing does not
// require an active client session first.
const queryPort = computed(() => {
  const value = route.query.port
  if (typeof value !== 'string') return ''
  const trimmed = value.trim()
  if (!trimmed || /^(tcp|udp|bt):/i.test(trimmed)) return ''
  return trimmed
})

const port = computed(
  () => connection.session?.port || queryPort.value || connection.lastSerial || '',
)
const images = computed(() => firmware.images)
const selected = computed(() => images.value.find((image) => image.file === selectedImage.value) ?? null)
const isUsb = computed(
  () => connection.transport === 'usb' || (!connection.isConnected && Boolean(queryPort.value)),
)
const headerUsbActive = computed(() => isUsb.value || flashStarted.value)
const headerUsbLabel = computed(() => {
  if (isUsb.value && connection.isConnected) return settings.t('flash.usbConnected')
  if (isUsb.value) return settings.t('flash.usbSelected')
  return settings.t('flash.usbOnly')
})
const flashTargetPort = computed(() => flashPort.value || port.value)
const needsConnection = computed(
  () =>
    !queryPort.value &&
    !connection.isConnected &&
    !flashStarted.value &&
    !firmware.flashing &&
    !firmware.flashResult,
)

const flashImages = computed(() => {
  const files: string[] = []
  if (bootromEnabled.value && firmware.bootrom) files.push(firmware.bootrom)
  if (selected.value) files.push(selected.value.file)
  return files
})

const canFlash = computed(() => {
  if (!isDesktop.value || firmware.flashing || firmware.downloading) return false
  if (!firmware.installed || !selected.value || !flashTargetPort.value) return false
  // After a failed flash the device can be left in its bootloader, so a
  // normal client session is not required to retry on the same port.
  return (isUsb.value && (connection.isConnected || Boolean(queryPort.value))) || flashStarted.value
})

const disabledReason = computed(() => {
  if (!isDesktop.value) return settings.t('flash.requiresDesktop')
  if (!isUsb.value && !flashStarted.value) return settings.t('flash.requiresUsb')
  if (!firmware.installed) return settings.t('flash.requiresBundle')
  if (!selected.value) return settings.t('flash.requiresImage')
  if (!flashTargetPort.value) return settings.t('flash.requiresPort')
  return ''
})

const stageLabel = computed(() => {
  switch (firmware.progress.stage) {
    case 'fetching':
      return settings.t('flash.progressFetching')
    case 'downloading':
      return settings.t('flash.progressDownloading', { size: formatBytes(firmware.progress.total) })
    case 'verifying':
      return settings.t('flash.progressVerifying')
    case 'extracting':
      return settings.t('flash.progressExtracting')
    default:
      return settings.t('flash.progressDone')
  }
})

const installDate = computed(() =>
  formatDate(firmware.status?.installedAt ?? null, settings.resolvedLocale),
)

const bundlePath = computed(() => shortPath(firmware.status?.path ?? '', 44))
const releaseChecksum = computed(() => firmware.release?.checksum?.slice(0, 20) ?? '')

function recommendImage(list: FirmwareImage[]): FirmwareImage | null {
  if (!list.length) return null
  const device = connection.device
  // Without a session there is no hardware identification to recommend from.
  if (!device) return null
  const haystack = [device?.target, device?.hardware, device?.mcu, device?.raw]
    .filter(Boolean)
    .join(' ')
    .toUpperCase()
  const pick = (...names: string[]) => {
    for (const name of names) {
      const match = list.find((image) => image.name.toUpperCase() === name)
      if (match) return match
    }
    return null
  }

  if (/\bPM5\b|PROXMARK5/.test(haystack)) {
    if (/BWM|ESP32|BLUETOOTH/.test(haystack)) return pick('PM5_BWM') ?? pick('PM5')
    return pick('PM5')
  }
  if (/ICOPYX/.test(haystack)) return pick('PM3ICOPYX_FLASH')
  if (/ULTIMATE/.test(haystack)) return pick('PM3ULTIMATE')
  if (/RDV4/.test(haystack)) {
    if (/BT.?ADD|FPC USART/.test(haystack)) return pick('PM3RDV4_BTADDON') ?? pick('PM3RDV4')
    return pick('PM3RDV4') ?? pick('PM3RDV4_BTADDON')
  }
  if (/GENERIC|PM3/.test(haystack)) {
    if (/SAM7S256|256 ?KB|256K FLASH/.test(haystack)) return pick('PM3GENERIC_256') ?? pick('PM3GENERIC')
    return pick('PM3GENERIC') ?? pick('PM3GENERIC_256')
  }
  return pick('PM3GENERIC') ?? list[0]
}

const recommended = computed(() => recommendImage(images.value))
const isRecommended = computed(
  () => Boolean(selected.value && recommended.value && selected.value.file === recommended.value.file),
)

function syncImage() {
  const list = images.value
  if (!list.length) {
    selectedImage.value = ''
    return
  }
  if (!imageTouched.value && recommended.value) {
    selectedImage.value = recommended.value.file
    return
  }
  if (selectedImage.value && list.some((image) => image.file === selectedImage.value)) return
  selectedImage.value = (recommended.value ?? list[0]).file
}

watch(images, syncImage, { immediate: true, deep: true })
watch(
  () => connection.device,
  () => syncImage(),
  { deep: true },
)

watch(
  () => firmware.flashLog,
  () => {
    void nextTick(() => {
      if (logEl.value) logEl.value.scrollTop = logEl.value.scrollHeight
    })
  },
)

function goBack() {
  if (firmware.flashing) {
    toast.warning(settings.t('flash.flashInProgress'), settings.t('flash.flashInProgressBody'))
    return
  }
  void router.push('/')
}

function selectImage(image: FirmwareImage) {
  if (firmware.flashing) return
  imageTouched.value = true
  selectedImage.value = image.file
}

function toggleBootrom() {
  if (!firmware.bootrom) return
  bootromEnabled.value = !bootromEnabled.value
}

function openRelease() {
  if (firmware.release) void openExternal(firmware.release.htmlUrl)
}

async function runDownload() {
  try {
    await firmware.download()
  } catch {
    /* the firmware store surfaces the error */
  }
}

function openFlashConfirm() {
  if (!canFlash.value) {
    toast.warning(settings.t('flash.notReady'), disabledReason.value)
    return
  }
  confirmOpen.value = true
}

function delay(ms: number) {
  return new Promise((resolve) => window.setTimeout(resolve, ms))
}

function portKey(value: string): string {
  return value
    .trim()
      .replace(/^\\\\\.\\/, '')
    .toLowerCase()
}

async function portIsPresent(targetPort: string): Promise<boolean | null> {
  try {
    const ports = await listSerialPorts()
    return ports.some((entry) => portKey(entry.path) === portKey(targetPort))
  } catch {
    // Enumeration can fail while the device re-enumerates; try connecting.
    return null
  }
}

async function reconnectDevice(targetPort: string) {
  if (!targetPort) return
  reconnectBusy.value = true
  reconnectError.value = ''
  try {
    for (let attempt = 0; attempt < 6; attempt += 1) {
      await delay(attempt === 0 ? 2400 : 1500)
      const present = await portIsPresent(targetPort)
      if (present === false) continue
      try {
        await connection.connectUsb(targetPort, false)
        toast.success(settings.t('flash.reconnected'), targetPort)
        return
      } catch {
        /* the device is still rebooting; retry */
      }
    }
    reconnectError.value = settings.t('flash.reconnectFailed')
  } finally {
    reconnectBusy.value = false
  }
}

async function runFlash() {
  const targetPort = flashTargetPort.value
  if (!targetPort || !canFlash.value) return
  confirmOpen.value = false
  flashStarted.value = true
  flashPort.value = targetPort
  firmware.resetFlashState()

  try {
    await connection.disconnect(true)
    const result = await firmware.flash(
      targetPort,
      flashImages.value,
      bootromEnabled.value && Boolean(firmware.bootrom),
    )
    if (result?.status === 0) {
      await reconnectDevice(targetPort)
    }
  } catch {
    /* the firmware store surfaces the error and keeps the log */
  }
}

async function retryReconnect() {
  await reconnectDevice(flashPort.value || port.value)
}

onMounted(async () => {
  await platform.init()
  if (isTauri) await firmware.init()
})

onUnmounted(() => {
  if (firmware.flashing) return
  firmware.resetFlashState()
})
</script>

<template>
  <div class="page flash-page">
    <header class="page-head">
      <div>
        <button class="back-link" @click="goBack">
          <ArrowLeft :size="14" />
          {{ settings.t('flash.back') }}
        </button>
        <h1 class="page-title">{{ settings.t('flash.title') }}</h1>
        <p class="page-subtitle">{{ settings.t('flash.subtitle') }}</p>
      </div>
      <div class="head-actions">
        <span class="badge" :class="headerUsbActive ? 'badge--accent' : 'badge--warning'">
          <Usb :size="11" />
          {{ headerUsbLabel }}
        </span>
      </div>
    </header>

    <section v-if="!isTauri || !isDesktop" class="panel flash-card flash-empty">
      <span class="flash-empty__icon"><AlertTriangle :size="22" /></span>
      <div>
        <h2>{{ settings.t('flash.requiresDesktopTitle') }}</h2>
        <p>{{ settings.t('flash.requiresDesktopBody') }}</p>
      </div>
      <button class="btn btn--outline" @click="goBack">{{ settings.t('flash.back') }}</button>
    </section>

    <section v-else-if="needsConnection" class="panel flash-card flash-empty">
      <span class="flash-empty__icon"><Usb :size="22" /></span>
      <div>
        <h2>{{ settings.t('flash.connectTitle') }}</h2>
        <p>{{ settings.t('flash.connectBody') }}</p>
      </div>
      <button class="btn btn--primary" @click="goBack">
        <Usb :size="15" />
        {{ settings.t('flash.connectAction') }}
      </button>
    </section>

    <div v-else class="flash-layout">
      <div class="flash-main">
        <section class="panel flash-card">
          <div class="flash-card__head">
            <div>
              <h2 class="flash-card__title">{{ settings.t('flash.bundleTitle') }}</h2>
              <p class="flash-card__hint">{{ settings.t('flash.bundleHint') }}</p>
            </div>
            <span class="badge" :class="firmware.installed ? 'badge--accent' : 'badge--warning'">
              {{ firmware.installed ? settings.t('flash.bundleReady') : settings.t('flash.bundleMissing') }}
            </span>
          </div>

          <div v-if="firmware.checking && !firmware.release" class="bundle-loading">
            <span class="spinner spinner--sm" />
            <span>{{ settings.t('flash.checking') }}</span>
          </div>

          <div v-else-if="firmware.release" class="release-box">
            <div class="release-box__top">
              <div>
                <span class="release-box__eyebrow">{{ settings.t('flash.release') }}</span>
                <strong>{{ settings.t('flash.releaseTag', { tag: firmware.release.tag }) }}</strong>
              </div>
              <button class="icon-btn icon-btn--bordered" :title="settings.t('flash.openRelease')" @click="openRelease">
                <ExternalLink :size="15" />
              </button>
            </div>
            <div class="release-box__meta">
              <span class="mono">{{ firmware.release.assetName }}</span>
              <span>·</span>
              <span>{{ formatBytes(firmware.release.assetSize) }}</span>
            </div>
            <div v-if="releaseChecksum" class="release-box__sha mono">SHA-256 · {{ releaseChecksum }}…</div>
          </div>

          <div v-else-if="!firmware.checking" class="bundle-empty">
            <Info :size="16" />
            <div>
              <strong>{{ settings.t('flash.noRelease') }}</strong>
              <p>{{ firmware.error || settings.t('flash.noReleaseBody') }}</p>
            </div>
          </div>

          <div v-if="firmware.installed" class="bundle-installed">
            <div class="bundle-installed__row">
              <span>{{ settings.t('flash.bundleCommit') }}</span>
              <strong class="mono">{{ firmware.status?.commit?.slice(0, 12) || '—' }}</strong>
            </div>
            <div class="bundle-installed__row">
              <span>{{ settings.t('flash.installedAt') }}</span>
              <strong>{{ installDate }}</strong>
            </div>
            <div class="bundle-installed__row">
              <span>{{ settings.t('flash.path') }}</span>
              <strong class="mono" :title="firmware.status?.path">{{ bundlePath }}</strong>
            </div>
          </div>

          <div v-if="firmware.downloading" class="download-progress">
            <div class="download-progress__head">
              <span>{{ stageLabel }}</span>
              <span class="mono">{{ firmware.progressPercent }}%</span>
            </div>
            <div class="progress-track">
              <span class="progress-fill" :style="{ width: `${firmware.progressPercent}%` }" />
            </div>
          </div>

          <p v-if="firmware.error && firmware.release" class="bundle-error">
            <Info :size="13" />
            {{ firmware.error }}
          </p>

          <div class="bundle-actions">
            <button
              class="btn btn--primary"
              :disabled="firmware.downloading || firmware.checking || !firmware.release"
              @click="runDownload"
            >
              <span v-if="firmware.downloading" class="spinner spinner--sm" />
              <Download v-else :size="15" />
              {{
                firmware.downloading
                  ? settings.t('flash.downloading')
                  : firmware.installed
                    ? settings.t('flash.redownload')
                    : settings.t('flash.download')
              }}
            </button>
            <button
              class="btn btn--outline"
              :disabled="firmware.checking || firmware.downloading"
              @click="firmware.checkRelease()"
            >
              <RefreshCw :size="14" :class="{ spinning: firmware.checking }" />
              {{ settings.t('flash.retry') }}
            </button>
          </div>
        </section>

        <section v-if="images.length" class="panel flash-card">
          <div class="flash-card__head">
            <div>
              <h2 class="flash-card__title">{{ settings.t('flash.imageTitle') }}</h2>
              <p class="flash-card__hint">{{ settings.t('flash.imageHint') }}</p>
            </div>
            <span v-if="isRecommended" class="badge badge--accent">
              <Check :size="10" />
              {{ settings.t('flash.recommended') }}
            </span>
          </div>

          <div class="image-list">
            <button
              v-for="image in images"
              :key="image.file"
              class="image-option"
              :class="{ 'image-option--active': selectedImage === image.file }"
              :disabled="firmware.flashing"
              @click="selectImage(image)"
            >
              <span class="image-option__radio" />
              <span class="image-option__main">
                <strong>
                  {{ image.name }}
                  <span v-if="recommended && recommended.file === image.file" class="image-option__tag">
                    {{ settings.t('flash.recommended') }}
                  </span>
                </strong>
                <span class="mono">{{ image.file }}</span>
              </span>
              <span class="image-option__meta">
                <span v-if="image.platform">{{ image.platform }}</span>
                <span v-if="image.extras">{{ image.extras }}</span>
                <span v-if="image.sizeKb" class="mono">{{ image.sizeKb }} KB</span>
              </span>
            </button>
          </div>

          <p v-if="isRecommended" class="image-hint">
            <ShieldCheck :size="13" />
            {{ settings.t('flash.recommendedHint') }}
          </p>
          <p v-else-if="!connection.device" class="image-hint image-hint--warning">
            <Info :size="13" />
            {{ settings.t('flash.imageNoDevice') }}
          </p>
          <p v-else class="image-hint image-hint--warning">
            <AlertTriangle :size="13" />
            {{ settings.t('flash.imageUnknown') }}
          </p>

          <div class="advanced-box">
            <div class="advanced-box__head">
              <span>{{ settings.t('flash.optionsTitle') }}</span>
              <span class="badge">{{ settings.t('flash.advanced') }}</span>
            </div>
            <div class="option-row" :class="{ 'option-row--disabled': !firmware.bootrom }">
              <div>
                <strong>{{ settings.t('flash.bootromOption') }}</strong>
                <span>{{ firmware.bootrom ? settings.t('flash.bootromHint') : settings.t('flash.bootromMissing') }}</span>
              </div>
              <button
                class="switch"
                :class="{ 'switch--on': bootromEnabled }"
                role="switch"
                :aria-checked="bootromEnabled"
                :disabled="!firmware.bootrom"
                @click="toggleBootrom"
              />
            </div>
          </div>
        </section>

        <section class="panel flash-card flash-action">
          <div class="flash-action__copy">
            <span class="flash-action__icon"><Zap :size="18" /></span>
            <div>
              <h2>{{ settings.t('flash.actionTitle') }}</h2>
              <p>{{ settings.t('flash.actionHint') }}</p>
              <p v-if="disabledReason" class="flash-action__reason">
                <Info :size="13" />
                {{ disabledReason }}
              </p>
            </div>
          </div>
          <button class="btn btn--primary btn--flash" :disabled="!canFlash" @click="openFlashConfirm">
            <Zap :size="16" />
            {{ settings.t('flash.start') }}
          </button>
        </section>

        <section v-if="firmware.flashing || firmware.flashResult || firmware.flashError || reconnectBusy || reconnectError" class="panel flash-card log-card">
          <div class="flash-card__head">
            <div>
              <h2 class="flash-card__title">
                <Terminal :size="15" />
                {{ settings.t('flash.logTitle') }}
              </h2>
              <p class="flash-card__hint">{{ settings.t('flash.logHint') }}</p>
            </div>
            <span v-if="firmware.flashing" class="badge badge--warning">
              <span class="spinner spinner--sm" />
              {{ settings.t('flash.flashing') }}
            </span>
            <span v-else-if="firmware.flashSucceeded" class="badge badge--accent">
              <Check :size="10" />
              {{ settings.t('flash.complete') }}
            </span>
            <span v-else-if="firmware.flashError" class="badge badge--danger">
              <AlertTriangle :size="10" />
              {{ settings.t('flash.failed') }}
            </span>
          </div>

          <p v-if="/ARM firmware does not match/i.test(firmware.flashOutput)" class="source-hash-note">
            <Info :size="13" />
            {{ settings.t('flash.sourceHashNote') }}
          </p>

          <div v-if="firmware.flashSucceeded" class="result-box result-box--ok">
            <Check :size="20" />
            <div>
              <strong>{{ settings.t('flash.completeTitle') }}</strong>
              <p>{{ settings.t('flash.completeBody') }}</p>
            </div>
          </div>
          <div v-else-if="firmware.flashError" class="result-box result-box--danger">
            <AlertTriangle :size="20" />
            <div>
              <strong>{{ settings.t('flash.failed') }}</strong>
              <p>{{ firmware.flashError }}</p>
            </div>
          </div>

          <div v-if="reconnectBusy || reconnectError" class="reconnect-box">
            <span v-if="reconnectBusy" class="spinner spinner--sm" />
            <RotateCw v-else :size="15" />
            <span>{{ reconnectBusy ? settings.t('flash.reconnecting') : reconnectError }}</span>
            <button v-if="!reconnectBusy && reconnectError" class="btn btn--outline btn--sm" @click="retryReconnect">
              <RotateCw :size="13" />
              {{ settings.t('flash.reconnect') }}
            </button>
          </div>

          <pre ref="logEl" class="flash-log">{{ firmware.flashOutput || settings.t('flash.logEmpty') }}</pre>
        </section>
      </div>

      <aside class="flash-side">
        <section class="panel flash-card summary-card">
          <h2 class="flash-card__title">{{ settings.t('flash.summaryTitle') }}</h2>
          <div class="summary-rows">
            <div>
              <span>{{ settings.t('flash.port') }}</span>
              <strong class="mono">{{ flashPort || port || '—' }}</strong>
            </div>
            <div>
              <span>{{ settings.t('flash.transport') }}</span>
              <strong>{{ isUsb || flashStarted ? settings.t('home.transportUsb') : settings.t(connection.transportKey) }}</strong>
            </div>
            <div>
              <span>{{ settings.t('flash.bundle') }}</span>
              <strong>{{ firmware.installed ? settings.t('flash.bundleReady') : settings.t('flash.bundleMissing') }}</strong>
            </div>
            <div v-if="selected">
              <span>{{ settings.t('flash.confirmImage') }}</span>
              <strong class="mono">{{ selected.name }}</strong>
            </div>
          </div>
          <div class="summary-note">
            <HardDriveDownload :size="14" />
            <span>{{ settings.t('flash.bundleHint') }}</span>
          </div>
        </section>

        <section class="panel flash-card summary-card">
          <h2 class="flash-card__title">{{ settings.t('flash.warningTitle') }}</h2>
          <ul class="warning-list">
            <li><ShieldAlert :size="13" />{{ settings.t('flash.warning1') }}</li>
            <li><ShieldAlert :size="13" />{{ settings.t('flash.warning2') }}</li>
            <li><ShieldAlert :size="13" />{{ settings.t('flash.warning3') }}</li>
          </ul>
        </section>
      </aside>
    </div>

    <Modal
      :open="confirmOpen"
      :title="settings.t('flash.confirmTitle')"
      :subtitle="settings.t('flash.confirmBody')"
      @close="confirmOpen = false"
    >
      <div class="confirm-card">
        <div class="confirm-row">
          <span>{{ settings.t('flash.confirmPort') }}</span>
          <strong class="mono">{{ flashTargetPort || '—' }}</strong>
        </div>
        <div class="confirm-row">
          <span>{{ settings.t('flash.confirmImage') }}</span>
          <strong class="mono">{{ selected?.file || '—' }}</strong>
        </div>
        <div v-if="bootromEnabled && firmware.bootrom" class="confirm-row">
          <span>{{ settings.t('flash.confirmBootrom') }}</span>
          <strong class="mono">{{ firmware.bootrom }}</strong>
        </div>
        <div class="confirm-warning">
          <AlertTriangle :size="15" />
          <span>{{ settings.t('flash.confirmWarning') }}</span>
        </div>
      </div>
      <template #foot>
        <button class="btn btn--ghost" @click="confirmOpen = false">
          {{ settings.t('common.cancel') }}
        </button>
        <button class="btn btn--primary" :disabled="firmware.flashing" @click="runFlash">
          <Zap :size="15" />
          {{ settings.t('flash.confirmGo') }}
        </button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
.flash-page {
  padding-bottom: 48px;
}

.back-link {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  margin-bottom: 12px;
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
  transition: color var(--transition);
}

.back-link:hover {
  color: var(--text);
}

.flash-layout {
  display: grid;
  grid-template-columns: minmax(0, 1.55fr) minmax(280px, 0.75fr);
  gap: 16px;
  align-items: start;
}

.flash-main,
.flash-side {
  display: flex;
  flex-direction: column;
  gap: 16px;
  min-width: 0;
}

.flash-card {
  padding: 16px;
}

.flash-card__head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 12px;
}

.flash-card__title {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 13px;
  font-weight: 600;
  color: var(--text);
}

.flash-card__title svg {
  color: var(--muted);
}

.flash-card__hint {
  margin-top: 3px;
  color: var(--muted);
  font-size: 11.5px;
  line-height: 1.55;
}

.flash-empty {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 20px;
}

.flash-empty__icon {
  display: grid;
  place-items: center;
  width: 36px;
  height: 36px;
  border-radius: var(--radius-md);
  background: var(--panel-strong);
  color: var(--warning);
  flex: none;
}

.flash-empty h2 {
  font-size: 13px;
  font-weight: 600;
}

.flash-empty p {
  margin-top: 3px;
  color: var(--muted);
  font-size: 12px;
  line-height: 1.55;
}

.flash-empty .btn {
  margin-left: auto;
  flex: none;
}

/* ---------------------------------------------------------------- bundle */

.bundle-loading,
.bundle-empty {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--panel-inset);
  color: var(--muted);
  font-size: 11.5px;
  line-height: 1.55;
}

.bundle-empty strong {
  display: block;
  color: var(--text-soft);
  font-size: 12px;
  font-weight: 500;
}

.bundle-empty p {
  margin-top: 2px;
}

.release-box {
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--panel-inset);
}

.release-box__top {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
}

.release-box__eyebrow {
  display: block;
  color: var(--muted);
  font-size: 11px;
}

.release-box__top strong {
  display: block;
  margin-top: 2px;
  color: var(--text);
  font-size: 12.5px;
  font-weight: 500;
}

.release-box__meta {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 7px;
  color: var(--muted);
  font-size: 11px;
}

.release-box__sha {
  margin-top: 4px;
  color: var(--faint);
  font-size: 10.5px;
}

.bundle-installed {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
  gap: 8px 14px;
  margin-top: 10px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--panel-inset);
}

.bundle-installed__row {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.bundle-installed__row span {
  color: var(--muted);
  font-size: 11px;
}

.bundle-installed__row strong {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-soft);
  font-size: 11.5px;
}

.download-progress {
  margin-top: 12px;
}

.download-progress__head {
  display: flex;
  justify-content: space-between;
  margin-bottom: 6px;
  color: var(--muted);
  font-size: 11.5px;
}

.progress-track {
  height: 4px;
  border-radius: 99px;
  background: var(--panel-strong);
  overflow: hidden;
}

.progress-fill {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
  transition: width 180ms linear;
}

.bundle-error {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  margin-top: 10px;
  color: var(--danger);
  font-size: 11.5px;
  line-height: 1.5;
}

.bundle-error svg {
  flex: none;
  margin-top: 1px;
}

.bundle-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 12px;
}

/* ---------------------------------------------------------------- images */

.image-list {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  overflow: hidden;
}

.image-option {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 9px 12px;
  border-bottom: 1px solid var(--border);
  background: transparent;
  text-align: left;
  transition: background var(--transition);
}

.image-option:last-child {
  border-bottom: 0;
}

.image-option:hover:not(:disabled) {
  background: var(--panel-hover);
}

.image-option--active {
  background: var(--panel-strong);
}

.image-option__radio {
  position: relative;
  width: 14px;
  height: 14px;
  border: 1px solid var(--border-strong);
  border-radius: 50%;
  flex: none;
}

.image-option--active .image-option__radio {
  border-color: var(--accent);
}

.image-option--active .image-option__radio::after {
  content: '';
  position: absolute;
  inset: 3px;
  border-radius: 50%;
  background: var(--accent);
}

.image-option__main {
  display: flex;
  flex-direction: column;
  gap: 2px;
  flex: 1;
  min-width: 0;
}

.image-option__main strong {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--text);
  font-size: 12.5px;
  font-weight: 500;
}

.image-option__main > span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--muted);
  font-size: 11px;
}

.image-option__tag {
  padding: 0 5px;
  border: 1px solid var(--border);
  border-radius: var(--radius-xs);
  color: var(--muted);
  font-size: 10px;
  font-weight: 500;
  line-height: 15px;
}

.image-option__meta {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 1px;
  color: var(--faint);
  font-size: 10.5px;
  flex: none;
}

.image-hint {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  margin-top: 9px;
  color: var(--muted);
  font-size: 11.5px;
  line-height: 1.5;
}

.image-hint--warning {
  color: var(--warning);
}

.image-hint svg {
  flex: none;
  margin-top: 1px;
}

.advanced-box {
  margin-top: 14px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

.advanced-box__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 8px;
  color: var(--muted);
  font-size: 11.5px;
  font-weight: 500;
}

.option-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 8px 0;
}

.option-row strong {
  display: block;
  color: var(--text-soft);
  font-size: 12.5px;
  font-weight: 500;
}

.option-row span {
  display: block;
  margin-top: 2px;
  color: var(--muted);
  font-size: 11.5px;
  line-height: 1.45;
}

.option-row--disabled {
  opacity: 0.55;
}

/* ---------------------------------------------------------------- action */

.flash-action {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 20px;
}

.flash-action__copy {
  display: flex;
  gap: 11px;
  align-items: flex-start;
}

.flash-action__icon {
  display: grid;
  place-items: center;
  width: 32px;
  height: 32px;
  border-radius: var(--radius-md);
  background: var(--accent-dim);
  color: var(--accent);
  flex: none;
}

.flash-action h2 {
  font-size: 13px;
  font-weight: 600;
  color: var(--text);
}

.flash-action p {
  margin-top: 3px;
  color: var(--muted);
  font-size: 11.5px;
  line-height: 1.5;
}

.flash-action__reason {
  display: flex;
  align-items: center;
  gap: 5px;
  color: var(--warning) !important;
}

.flash-action__reason svg {
  flex: none;
}

.btn--flash {
  min-width: 160px;
  flex: none;
}

/* ---------------------------------------------------------------- side */

.summary-card {
  padding: 14px 16px;
}

.summary-rows {
  display: flex;
  flex-direction: column;
  gap: 0;
  margin-top: 8px;
}

.summary-rows > div {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  padding: 6px 0;
  border-bottom: 1px solid var(--border);
  font-size: 12px;
}

.summary-rows > div:last-child {
  border-bottom: 0;
}

.summary-rows span {
  color: var(--muted);
}

.summary-rows strong {
  max-width: 62%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-soft);
  font-weight: 500;
  text-align: right;
}

.summary-note {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  margin-top: 10px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
  color: var(--muted);
  font-size: 11px;
  line-height: 1.5;
}

.summary-note svg {
  flex: none;
  color: var(--faint);
  margin-top: 1px;
}

.warning-list {
  display: flex;
  flex-direction: column;
  gap: 7px;
  margin-top: 8px;
}

.warning-list li {
  display: flex;
  gap: 7px;
  color: var(--muted);
  font-size: 11.5px;
  line-height: 1.5;
}

.warning-list svg {
  flex: none;
  color: var(--warning);
  margin-top: 1px;
}

/* ---------------------------------------------------------------- log */

.source-hash-note {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  margin-bottom: 10px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--warning-dim);
  color: var(--warning);
  font-size: 11px;
  line-height: 1.5;
}

.source-hash-note svg {
  flex: none;
  margin-top: 1px;
}

.result-box {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  margin-bottom: 10px;
}

.result-box--ok {
  background: var(--accent-faint);
  color: var(--success);
}

.result-box--danger {
  background: var(--danger-dim);
  color: var(--danger);
}

.result-box strong {
  display: block;
  font-size: 12.5px;
  font-weight: 500;
}

.result-box p {
  margin-top: 2px;
  color: var(--text-soft);
  font-size: 11.5px;
  line-height: 1.5;
}

.reconnect-box {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-bottom: 10px;
  color: var(--warning);
  font-size: 11.5px;
}

.reconnect-box .btn {
  margin-left: auto;
}

.flash-log {
  max-height: 320px;
  overflow: auto;
  margin: 0;
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-deep);
  color: var(--text-soft);
  font-family: var(--font-mono);
  font-size: 11px;
  line-height: 1.6;
  white-space: pre-wrap;
  word-break: break-word;
  scrollbar-width: thin;
}

.spinning {
  animation: spin 0.9s linear infinite;
}

/* ---------------------------------------------------------------- confirm */

.confirm-card {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.confirm-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--panel-inset);
  font-size: 12px;
}

.confirm-row span {
  color: var(--muted);
}

.confirm-row strong {
  color: var(--text-soft);
  font-weight: 500;
  text-align: right;
}

.confirm-warning {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  margin-top: 4px;
  padding: 9px 10px;
  border-radius: var(--radius-sm);
  background: var(--danger-dim);
  color: var(--danger);
  font-size: 11.5px;
  line-height: 1.5;
}

.confirm-warning svg {
  flex: none;
  margin-top: 1px;
}

@media (max-width: 1080px) {
  .flash-layout {
    grid-template-columns: minmax(0, 1fr);
  }

  .flash-side {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 720px) {
  .flash-page {
    padding-bottom: calc(76px + env(safe-area-inset-bottom));
  }

  .flash-empty {
    flex-direction: column;
    align-items: flex-start;
  }

  .flash-empty .btn {
    margin-left: 0;
  }

  .flash-side {
    grid-template-columns: minmax(0, 1fr);
  }

  .flash-action {
    flex-direction: column;
    align-items: stretch;
  }

  .btn--flash {
    width: 100%;
  }

  .flash-card__head {
    flex-direction: column;
    gap: 8px;
  }

  .bundle-actions {
    flex-direction: column;
  }

  .bundle-actions .btn {
    width: 100%;
  }
}
</style>
