import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import {
  checkFirmware,
  downloadFirmware,
  flashFirmware,
  getFirmwareRelease,
  isTauri,
  type FirmwareImage,
  type FirmwareInstallResult,
  type FirmwareProgress,
  type FirmwareReleaseInfo,
  type FirmwareStatus,
  type FlashResult,
} from '@/services/backend'
import { errorMessage } from '@/utils/format'
import { stripAnsi } from '@/utils/ansi'
import { useSettingsStore } from './settings'
import { useToastStore } from './toast'

interface FlashChunk {
  chunk: string
}

const MAX_LOG_LENGTH = 240_000

export const useFirmwareStore = defineStore('firmware', () => {
  const settings = useSettingsStore()
  const toast = useToastStore()

  const status = ref<FirmwareStatus | null>(null)
  const release = ref<FirmwareReleaseInfo | null>(null)
  const checking = ref(false)
  const downloading = ref(false)
  const flashing = ref(false)
  const initialised = ref(false)
  const error = ref('')
  const flashError = ref('')
  const progress = ref<FirmwareProgress>({ stage: 'done', downloaded: 0, total: 0 })
  const flashLog = ref('')
  const flashResult = ref<FlashResult | null>(null)

  let progressUnlisten: UnlistenFn | null = null
  let flashUnlisten: UnlistenFn | null = null

  const installed = computed(() => Boolean(status.value?.installed && status.value?.valid))
  const images = computed<FirmwareImage[]>(() => release.value?.images ?? status.value?.images ?? [])
  const bootrom = computed(() => release.value?.bootrom ?? status.value?.bootrom ?? null)
  const progressPercent = computed(() => {
    if (progress.value.stage === 'done') return 100
    if (progress.value.total <= 0) return 0
    return Math.min(100, Math.round((progress.value.downloaded / progress.value.total) * 100))
  })
  const flashOutput = computed(() => stripAnsi(flashLog.value))
  const flashSucceeded = computed(() => flashResult.value?.status === 0)

  function appendLog(chunk: string) {
    if (!chunk) return
    flashLog.value += chunk
    if (flashLog.value.length > MAX_LOG_LENGTH) {
      flashLog.value = flashLog.value.slice(flashLog.value.length - MAX_LOG_LENGTH)
    }
  }

  async function refreshStatus() {
    if (!isTauri) return
    try {
      status.value = await checkFirmware()
    } catch (caught) {
      error.value = errorMessage(caught)
    }
  }

  async function checkRelease() {
    if (checking.value) return
    checking.value = true
    error.value = ''
    try {
      const nextRelease = await getFirmwareRelease()
      release.value = nextRelease
      if (!nextRelease) error.value = settings.t('flash.noRelease')
    } catch (caught) {
      error.value = errorMessage(caught)
    } finally {
      checking.value = false
    }
  }

  async function init() {
    if (initialised.value) return
    initialised.value = true
    await Promise.allSettled([refreshStatus(), checkRelease()])
  }

  async function download(): Promise<FirmwareInstallResult | null> {
    if (downloading.value) return null
    downloading.value = true
    error.value = ''
    progress.value = { stage: 'fetching', downloaded: 0, total: 0 }

    if (isTauri) {
      progressUnlisten = await listen<FirmwareProgress>('firmware://progress', (event) => {
        progress.value = event.payload
      })
    }

    try {
      const result = await downloadFirmware()
      status.value = result.status
      release.value = result.release
      progress.value = { stage: 'done', downloaded: 1, total: 1 }
      toast.success(settings.t('flash.downloadComplete'))
      return result
    } catch (caught) {
      error.value = errorMessage(caught)
      progress.value = { stage: 'done', downloaded: 0, total: 0 }
      toast.error(settings.t('flash.downloadFailed'), error.value)
      throw caught
    } finally {
      downloading.value = false
      progressUnlisten?.()
      progressUnlisten = null
    }
  }

  async function flash(
    port: string,
    imageNames: string[],
    unlockBootloader = false,
  ): Promise<FlashResult | null> {
    if (flashing.value) return null
    flashing.value = true
    flashError.value = ''
    flashResult.value = null
    flashLog.value = ''

    if (isTauri) {
      flashUnlisten = await listen<FlashChunk>('flash://output', (event) => {
        appendLog(event.payload.chunk)
      })
    }

    try {
      const result = await flashFirmware(port, imageNames, unlockBootloader)
      flashResult.value = result
      // Events stream the output live; the command result is the complete,
      // ordered copy and avoids duplicated lines after the final chunk.
      if (result.output) flashLog.value = result.output
      if (result.status !== 0) {
        flashError.value = `${settings.t('flash.failed')} (status ${result.status})`
        toast.error(settings.t('flash.failed'), settings.t('flash.failedHint'))
      } else {
        toast.success(settings.t('flash.complete'), settings.t('flash.completeToastBody'))
      }
      return result
    } catch (caught) {
      flashError.value = errorMessage(caught)
      toast.error(settings.t('flash.failed'), flashError.value)
      throw caught
    } finally {
      flashing.value = false
      flashUnlisten?.()
      flashUnlisten = null
    }
  }

  function resetFlashState() {
    flashLog.value = ''
    flashResult.value = null
    flashError.value = ''
    progress.value = { stage: 'done', downloaded: 0, total: 0 }
  }

  function reset() {
    status.value = null
    release.value = null
    error.value = ''
    initialised.value = false
    resetFlashState()
  }

  return {
    status,
    release,
    checking,
    downloading,
    flashing,
    initialised,
    error,
    flashError,
    progress,
    flashLog,
    flashOutput,
    flashResult,
    flashSucceeded,
    installed,
    images,
    bootrom,
    progressPercent,
    init,
    refreshStatus,
    checkRelease,
    download,
    flash,
    resetFlashState,
    reset,
  }
})
