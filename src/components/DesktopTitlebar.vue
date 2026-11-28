<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { Copy, Minus, Square, X } from 'lucide-vue-next'
import BrandMark from './BrandMark.vue'
import { useSettingsStore } from '@/stores/settings'

const route = useRoute()
const settings = useSettingsStore()
const appWindow = getCurrentWindow()
const maximized = ref(false)
let unlisten: (() => void) | null = null

const pageName = computed(() => {
  if (route.name === 'terminal') return settings.t('nav.terminal')
  if (route.name === 'files') return settings.t('nav.files')
  if (route.name === 'settings') return settings.t('nav.settings')
  if (route.name === 'flash') return settings.t('flash.title')
  return settings.t('nav.home')
})

async function refreshMaximized() {
  try {
    maximized.value = await appWindow.isMaximized()
  } catch {
    maximized.value = false
  }
}

async function minimize() {
  await appWindow.minimize()
}

async function toggleMaximize() {
  await appWindow.toggleMaximize()
  await refreshMaximized()
}

async function close() {
  await appWindow.close()
}



onMounted(async () => {
  await refreshMaximized()
  unlisten = await appWindow.onResized(() => {
    void refreshMaximized()
  })
})

onUnmounted(() => {
  unlisten?.()
})
</script>

<template>
  <header class="titlebar" data-tauri-drag-region @dblclick="toggleMaximize">
    <div class="titlebar__identity" data-tauri-drag-region>
      <BrandMark :size="16" />
      <span class="titlebar__name" data-tauri-drag-region>Proxmark Studio</span>
      <span class="titlebar__slash" data-tauri-drag-region>/</span>
      <span class="titlebar__section" data-tauri-drag-region>{{ pageName }}</span>
    </div>

    <div class="titlebar__drag" data-tauri-drag-region />

    <div class="window-controls" @dblclick.stop>
      <button class="window-control" :title="settings.t('window.minimize')" :aria-label="settings.t('window.minimize')" @click.stop="minimize">
        <Minus :size="14" />
      </button>
      <button
        class="window-control"
        :title="settings.t(maximized ? 'window.restore' : 'window.maximize')"
        :aria-label="settings.t(maximized ? 'window.restore' : 'window.maximize')"
        @click.stop="toggleMaximize"
      >
        <Copy v-if="maximized" :size="12" />
        <Square v-else :size="11" />
      </button>
      <button class="window-control window-control--close" :title="settings.t('window.close')" :aria-label="settings.t('window.close')" @click.stop="close">
        <X :size="15" />
      </button>
    </div>
  </header>
</template>

<style scoped>
.titlebar {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  z-index: 90;
  display: flex;
  align-items: center;
  height: 38px;
  padding-left: 12px;
  background: var(--bg-deep);
  border-bottom: 1px solid var(--border);
  user-select: none;
  -webkit-user-select: none;
}

.titlebar__identity {
  display: flex;
  align-items: center;
  gap: 7px;
  flex: none;
}

.titlebar__name {
  font-size: 12px;
  font-weight: 600;
  color: var(--text-soft);
}

.titlebar__slash {
  margin-left: 2px;
  font-size: 12px;
  color: var(--faint);
}

.titlebar__section {
  font-size: 12px;
  color: var(--muted);
}

.titlebar__drag {
  flex: 1;
  height: 100%;
}

.window-controls {
  display: flex;
  align-items: stretch;
  height: 100%;
  flex: none;
}

.window-control {
  display: grid;
  place-items: center;
  width: 46px;
  height: 100%;
  color: var(--muted);
  transition:
    background var(--transition),
    color var(--transition);
}

.window-control:hover {
  color: var(--text);
  background: rgba(255, 255, 255, 0.06);
}

.window-control--close:hover {
  color: #ffffff;
  background: #c42b1c;
}

.window-control:focus-visible {
  outline-offset: -3px;
}

@media (max-width: 860px) {
  .titlebar {
    display: none;
  }
}
</style>
