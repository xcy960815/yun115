<script setup lang="ts">
import { NButton } from 'naive-ui'
import { useRouter } from 'vue-router'
import { useSession } from '../composables/useSession'

const router = useRouter()
const {
  bootstrap,
  login,
  loginStarting,
  loginError,
  loginStatusText,
  startLoginFlow,
  cancelLoginFlow,
  beginAppIdEdit
} = useSession()

function onEditAppId() {
  beginAppIdEdit()
  void router.push({ name: 'settings' })
}
</script>

<template>
  <main class="state-page login-page">
    <section class="panel login-card" aria-labelledby="login-title">
      <div class="login-qr-column">
        <div class="login-qr-box" :class="{ 'is-live': login }">
          <img v-if="login" class="qr-image" :src="login.qrDataUrl" alt="登录二维码" />
          <template v-else>
            <svg class="login-qr-placeholder" viewBox="0 0 96 96" fill="none" aria-hidden="true">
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
            <p>二维码将在本机生成</p>
          </template>
        </div>

        <p v-if="login" class="qr-status" aria-live="polite">{{ loginStatusText }}</p>

        <div class="login-qr-actions">
          <n-button
            v-if="!login"
            type="primary"
            block
            :loading="loginStarting"
            :disabled="loginStarting"
            @click="startLoginFlow"
          >
            {{ loginStarting ? '正在生成二维码…' : '生成登录二维码' }}
          </n-button>
          <n-button v-else secondary block @click="cancelLoginFlow">取消登录</n-button>
        </div>

        <p v-if="loginError" class="error-banner login-error" role="alert">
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
          <code class="settings-code login-app-id">{{ bootstrap?.appId }}</code>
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
