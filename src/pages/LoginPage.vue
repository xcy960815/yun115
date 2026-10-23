<script setup lang="ts">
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
  void router.push({ name: 'setup' })
}
</script>

<template>
  <main class="state-page">
    <section class="panel auth-panel">
      <div class="auth-copy">
        <p class="eyebrow">PKCE 扫码登录</p>
        <h2>用 115 手机客户端扫码。</h2>
        <p class="muted">
          二维码由 Rust 主进程在本机生成。扫码内容不会传给页面，授权后的 token
          只会写入系统钥匙串。
        </p>

        <p v-if="loginError" class="error-banner">
          {{ loginError.message }}
          <button type="button" class="inline-action" @click="startLoginFlow">重试</button>
        </p>

        <div v-if="!login" class="form-actions">
          <button type="button" class="button" :disabled="loginStarting" @click="startLoginFlow">
            {{ loginStarting ? '正在生成二维码…' : '生成登录二维码' }}
          </button>
          <button type="button" class="button button--ghost" @click="onEditAppId">
            更换 app_id
          </button>
        </div>

        <div v-else class="qr-panel">
          <img class="qr-image" :src="login.qrDataUrl" alt="登录二维码" />
          <p class="qr-status">{{ loginStatusText }}</p>
          <button type="button" class="button button--ghost" @click="cancelLoginFlow">
            取消登录
          </button>
        </div>
      </div>

      <aside class="auth-aside">
        <span class="aside-label">当前 app_id</span>
        <code class="app-id">{{ bootstrap?.appId }}</code>
        <ul class="privacy-list">
          <li>仅调用 115 官方开放平台接口。</li>
          <li>token 与刷新凭证只保存在 Rust 与系统钥匙串。</li>
          <li>页面只接收二维码图片和展示字段。</li>
        </ul>
      </aside>
    </section>
  </main>
</template>
