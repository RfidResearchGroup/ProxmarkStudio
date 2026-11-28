<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import {
  Check,
  ChevronRight,
  FolderOpen,
  Github,
  Home,
  Languages,
  Palette,
  Settings,
  Terminal,
  Usb,
} from 'lucide-vue-next'
import BrandMark from './BrandMark.vue'
import { useSettingsStore } from '@/stores/settings'
import { useConnectionStore } from '@/stores/connection'
import { usePlatformStore } from '@/stores/platform'
import { openExternal } from '@/services/backend'
import type { ThemeName } from '@/stores/settings'
import { APP_REPOSITORY } from '@/config/links'

const route = useRoute()
const settings = useSettingsStore()
const connection = useConnectionStore()
const platform = usePlatformStore()

const navItems = computed(() => [
  { name: 'home', to: '/', label: settings.t('nav.home'), icon: Home },
  { name: 'files', to: '/files', label: settings.t('nav.files'), icon: FolderOpen },
  { name: 'settings', to: '/settings', label: settings.t('nav.settings'), icon: Settings },
])

const statusLabel = computed(() => {
  if (connection.isConnected) return settings.t('shell.statusOnline')
  if (connection.status === 'connecting') return settings.t('shell.statusBusy')
  if (connection.status === 'error') return settings.t('home.statusError')
  return settings.t('shell.statusIdle')
})

const statusClass = computed(() => {
  if (connection.isConnected) return 'online'
  if (connection.status === 'connecting') return 'busy'
  if (connection.status === 'error') return 'error'
  return 'idle'
})

const version = computed(() => platform.info.version || '0.0.1-local')

const themes: ThemeName[] = ['abyss', 'midnight', 'carbon', 'nebula']

const languageOpen = ref(false)
const languageRoot = ref<HTMLElement | null>(null)
const languageOptions = computed(() => [
  { id: 'system' as const, label: settings.t('settings.followSystem') },
  { id: 'en' as const, label: settings.t('settings.english') },
  { id: 'zh' as const, label: settings.t('settings.chinese') },
])

function cycleTheme() {
  const index = themes.indexOf(settings.theme)
  settings.setTheme(themes[(index + 1) % themes.length])
}

function selectLocale(locale: 'system' | 'en' | 'zh') {
  settings.setLocale(locale)
  languageOpen.value = false
}

function onDocumentPointer(event: MouseEvent) {
  if (!languageOpen.value) return
  if (languageRoot.value && !languageRoot.value.contains(event.target as Node)) {
    languageOpen.value = false
  }
}

function onDocumentKey(event: KeyboardEvent) {
  if (event.key === 'Escape') languageOpen.value = false
}

onMounted(() => {
  document.addEventListener('pointerdown', onDocumentPointer)
  document.addEventListener('keydown', onDocumentKey)
})

onUnmounted(() => {
  document.removeEventListener('pointerdown', onDocumentPointer)
  document.removeEventListener('keydown', onDocumentKey)
})

function openRepository() {
  void openExternal(APP_REPOSITORY)
}
</script>

<template>
  <aside class="sidebar">
    <header class="brand">
      <BrandMark :size="26" />
      <div class="brand__text">
        <span class="brand__name">Proxmark Studio</span>
        <span class="brand__sub">{{ settings.t('shell.tagline') }}</span>
      </div>
    </header>

    <nav class="nav" :aria-label="settings.t('nav.main')">
      <span class="nav__label">{{ settings.t('nav.workspace') }}</span>
      <RouterLink
        v-for="item in navItems"
        :key="item.name"
        :to="item.to"
        replace
        class="nav__item"
        :class="{ 'nav__item--active': route.name === item.name }"
      >
        <component :is="item.icon" :size="16" :stroke-width="1.8" class="nav__icon" />
        <span>{{ item.label }}</span>
      </RouterLink>
    </nav>

    <div class="sidebar__spacer" />

    <RouterLink v-if="connection.isConnected" to="/terminal" class="session-card">
      <div class="session-card__top">
        <span class="status-dot status-dot--online" />
        <span class="session-card__state">{{ statusLabel }}</span>
        <ChevronRight :size="14" class="session-card__chevron" />
      </div>
      <div class="session-card__port mono truncate">{{ connection.portLabel }}</div>
      <div class="session-card__transport">
        <Terminal :size="12" />
        {{ settings.t('shell.openTerminal') }}
      </div>
    </RouterLink>

    <div v-else class="session-card">
      <div class="session-card__top">
        <span class="status-dot" :class="`status-dot--${statusClass}`" />
        <span class="session-card__state">{{ statusLabel }}</span>
      </div>
      <div class="session-card__port session-card__port--muted truncate">
        {{ settings.t('shell.noSession') }}
      </div>
      <div class="session-card__transport">
        <Usb :size="12" />
        {{ platform.osLabel }} · {{ platform.info.arch }}
      </div>
    </div>

    <footer class="sidebar__foot">
      <div class="foot-actions">
        <div ref="languageRoot" class="language-wrap">
          <button
            class="icon-btn"
            :title="settings.t('shell.language')"
            aria-haspopup="menu"
            :aria-expanded="languageOpen"
            @click="languageOpen = !languageOpen"
          >
            <Languages :size="15" />
          </button>
          <Transition name="fade">
            <div v-if="languageOpen" class="language-menu" role="menu">
              <button
                v-for="option in languageOptions"
                :key="option.id"
                class="language-menu__item"
                :class="{ 'language-menu__item--active': settings.localePreference === option.id }"
                role="menuitemradio"
                :aria-checked="settings.localePreference === option.id"
                @click="selectLocale(option.id)"
              >
                <span>{{ option.label }}</span>
                <Check v-if="settings.localePreference === option.id" :size="13" />
              </button>
            </div>
          </Transition>
        </div>
        <button class="icon-btn" :title="settings.t('shell.theme')" @click="cycleTheme">
          <Palette :size="15" />
        </button>
        <button class="icon-btn" title="GitHub" @click="openRepository">
          <Github :size="15" />
        </button>
      </div>
      <div class="foot-meta">
        <span class="mono">{{ settings.t('shell.version', { version }) }}</span>
        <span class="foot-dot" />
        <span>{{ settings.resolvedLocale === 'zh' ? '中文' : 'EN' }}</span>
      </div>
    </footer>
  </aside>
</template>

<style scoped>
.sidebar {
  position: sticky;
  top: 0;
  display: flex;
  flex-direction: column;
  width: var(--sidebar-width);
  height: 100vh;
  height: 100dvh;
  padding: 12px 10px 10px;
  background: var(--bg-deep);
  border-right: 1px solid var(--border);
  overflow: visible;
  flex: none;
  z-index: 10;
}

.brand {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 6px 8px 18px;
}

.brand__text {
  display: flex;
  flex-direction: column;
  min-width: 0;
  line-height: 1.25;
}

.brand__name {
  font-size: 13px;
  font-weight: 600;
  letter-spacing: -0.005em;
  color: var(--text);
}

.brand__sub {
  font-size: 11px;
  color: var(--muted);
  white-space: nowrap;
}

.nav {
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.nav__label {
  padding: 4px 8px 6px;
  font-size: 11px;
  font-weight: 500;
  color: var(--faint);
}

.nav__item {
  display: flex;
  align-items: center;
  gap: 9px;
  height: 32px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  color: var(--muted);
  font-size: 13px;
  font-weight: 500;
  transition:
    color var(--transition),
    background var(--transition);
}

.nav__item:hover {
  color: var(--text);
  background: var(--panel-hover);
}

.nav__item--active {
  color: var(--text);
  background: var(--panel-strong);
}

.nav__icon {
  color: var(--faint);
  flex: none;
}

.nav__item:hover .nav__icon {
  color: var(--muted);
}

.nav__item--active .nav__icon {
  color: var(--accent);
}

.sidebar__spacer {
  flex: 1;
  min-height: 24px;
}

.session-card {
  display: block;
  padding: 10px 11px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border);
  background: var(--panel);
  transition: border-color var(--transition);
}

a.session-card:hover {
  border-color: var(--border-strong);
}

.session-card__top {
  display: flex;
  align-items: center;
  gap: 7px;
}

.session-card__state {
  flex: 1;
  font-size: 12px;
  font-weight: 500;
  color: var(--text-soft);
}

.session-card__chevron {
  color: var(--faint);
  flex: none;
}

.session-card__port {
  margin-top: 6px;
  font-size: 11px;
  color: var(--text-soft);
}

.session-card__port--muted {
  color: var(--faint);
  font-family: var(--font-sans);
}

.session-card__transport {
  display: flex;
  align-items: center;
  gap: 5px;
  margin-top: 8px;
  padding-top: 8px;
  border-top: 1px solid var(--border);
  font-size: 11px;
  color: var(--muted);
}

.sidebar__foot {
  margin-top: 10px;
  padding: 8px 0 2px;
  border-top: 1px solid var(--border);
}

.foot-actions {
  display: flex;
  gap: 2px;
}

.foot-actions .icon-btn {
  flex: 1;
}

.language-wrap {
  position: relative;
  display: flex;
  flex: 1;
}

.language-wrap .icon-btn {
  width: 100%;
}

.language-menu {
  position: absolute;
  left: 0;
  bottom: calc(100% + 6px);
  z-index: 50;
  display: flex;
  flex-direction: column;
  gap: 1px;
  width: 176px;
  padding: 4px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--panel-solid);
  box-shadow: var(--shadow-md);
}

.language-menu__item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  height: 30px;
  padding: 0 8px;
  border-radius: var(--radius-xs);
  color: var(--text-soft);
  font-size: 12.5px;
  text-align: left;
}

.language-menu__item:hover {
  background: var(--panel-hover);
  color: var(--text);
}

.language-menu__item--active {
  color: var(--accent);
}

.foot-meta {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 8px;
  padding: 0 2px;
  font-size: 11px;
  color: var(--faint);
}

.foot-meta .mono {
  font-size: 11px;
}

.foot-dot {
  width: 2px;
  height: 2px;
  border-radius: 50%;
  background: var(--faint);
}
</style>
