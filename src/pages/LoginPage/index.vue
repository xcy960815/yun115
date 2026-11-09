<script setup lang="ts">
import { NButton } from 'naive-ui'
import { onMounted, onUnmounted } from 'vue'
import { useRouter } from 'vue-router'
import { useSession } from '../../composables/useSession'

const router = useRouter()
const {
  bootstrap,
  login,
  loginStarting,
  loginError,
  loginStatusText,
  configured,
  authenticated,
  startLoginFlow,
  cancelLoginFlow,
  beginAppIdEdit
} = useSession()

function onEditAppId() {
  beginAppIdEdit()
  void router.push({ name: 'settings' })
}

/** Cancel any active challenge, then start a fresh QR (retry / refresh). */
async function refreshQr() {
  cancelLoginFlow()
  await startLoginFlow()
}

onMounted(() => {
  // Router already sends unconfigured users to settings; still guard before calling OpenAPI.
  if (configured.value && !authenticated.value) {
    void startLoginFlow()
  }
})

onUnmounted(() => {
  cancelLoginFlow()
})
</script>

<template>
  <main :class="['state-page', 'login-page']">
    <section aria-labelledby="login-title" :class="['panel', 'login-card']">
      <div class="login-qr-column">
        <div :class="['login-qr-box', login ? 'is-live' : undefined]">
          <img v-if="login" :src="login.qrDataUrl" alt="登录二维码" class="qr-image" />
          <template v-else>
            <svg viewBox="0 0 96 96" fill="none" aria-hidden="true" class="login-qr-placeholder">
              <path
                d="M12 38V20a8 8 0 0 1 8-8h18M58 12h18a8 8 0 0 1 8 8v18M84 58v18a8 8 0 0 1-8 8H58M38 84H20a8 8 0 0 1-8-8V58"
                stroke="currentColor"
                stroke-width="4"
                stroke-linecap="round"
              />
              <rect
                x="34"
                y="34"
                width="28"
                height="28"
                rx="4"
                stroke="currentColor"
                stroke-width="4"
              />
              <path d="M42 42h12v12H42z" fill="currentColor" />
            </svg>
            <p v-if="loginError">二维码生成失败</p>
            <p v-else>{{ loginStarting ? '正在生成二维码…' : '正在准备二维码…' }}</p>
          </template>
        </div>

        <p v-if="login" aria-live="polite" class="qr-status">{{ loginStatusText }}</p>
        <p v-else-if="loginStarting" aria-live="polite" class="qr-status">正在生成二维码…</p>

        <div class="login-qr-actions">
          <template v-if="login">
            <n-button secondary block :disabled="loginStarting" @click="refreshQr">
              刷新二维码
            </n-button>
            <n-button quaternary block @click="cancelLoginFlow">取消登录</n-button>
          </template>
          <n-button v-else-if="!loginStarting" secondary block @click="startLoginFlow">
            重新生成二维码
          </n-button>
        </div>

        <p v-if="loginError" role="alert" :class="['error-banner', 'login-error']">
          {{ loginError.message }}
        </p>

        <p class="login-qr-hint">二维码由 Rust 主进程在本机生成，扫码内容不会传给页面。</p>
      </div>

      <div class="login-copy">
        <p class="eyebrow">115 开放平台</p>
        <h1 id="login-title">扫码登录</h1>
        <p class="login-lead">使用 115 手机客户端扫描二维码，确认后即可进入云盘。</p>

        <ol class="login-steps">
          <li>
            <span class="login-step-index">1</span>
            <div>
              <strong>打开手机客户端</strong>
              <p>在 115 手机客户端中选择「扫一扫」。</p>
            </div>
          </li>
          <li>
            <span class="login-step-index">2</span>
            <div>
              <strong>扫描左侧二维码</strong>
              <p>扫描后请在手机上确认本次登录。</p>
            </div>
          </li>
          <li>
            <span class="login-step-index">3</span>
            <div>
              <strong>完成授权</strong>
              <p>授权后的 token 只写入系统钥匙串。</p>
            </div>
          </li>
        </ol>

        <div class="login-app-row">
          <span class="login-app-label">当前 app_id</span>
          <code :class="['settings-code', 'login-app-id']">{{ bootstrap?.appId }}</code>
          <n-button text type="primary" size="small" @click="onEditAppId">更换</n-button>
        </div>

        <ul class="login-privacy">
          <li>仅调用 115 官方开放平台接口。</li>
          <li>token 与刷新凭证只保存在 Rust 与系统钥匙串。</li>
          <li>页面只接收二维码图片和展示字段。</li>
        </ul>
      </div>
    </section>
  </main>
</template>

<style lang="less" scoped>
@import './login.less';
</style>
