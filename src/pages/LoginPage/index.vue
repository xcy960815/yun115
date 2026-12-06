<script setup lang="ts">
import { NButton } from 'naive-ui'
import { onMounted, onUnmounted, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useSession } from '../../composables/useSession'

const router = useRouter()
const {
  login,
  loginStarting,
  loginError,
  loginStatusText,
  authenticated,
  loginCompleted,
  startLoginFlow,
  cancelLoginFlow
} = useSession()

/** Cancel any active challenge, then start a fresh QR (retry / refresh). */
async function refreshQr() {
  cancelLoginFlow()
  await startLoginFlow()
}

function cancelLoginAndLeave() {
  cancelLoginFlow()
  if (authenticated.value) void router.replace({ name: 'settings' })
}

onMounted(() => {
  void startLoginFlow()
})

watch(loginCompleted, () => {
  void router.replace({ name: 'settings' })
})

onUnmounted(() => {
  cancelLoginFlow()
})
</script>

<template>
  <main :class="['state-page', 'login-page']">
    <section aria-labelledby="login-title" :class="['panel', 'login-card']">
      <div class="login-copy">
        <h1 id="login-title">{{ authenticated ? '添加账号' : '扫码登录' }}</h1>
        <p class="login-lead">使用 115 手机客户端扫码，并在手机上确认。</p>
      </div>

      <div class="login-qr-column">
        <div :class="['login-qr-box', login ? 'is-live' : undefined]">
          <img v-if="login" :src="login.qrDataUrl" alt="登录二维码" class="qr-image" />
          <div v-else-if="loginError" role="alert" class="login-qr-error">
            <span class="login-error-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24" fill="none">
                <circle cx="12" cy="12" r="8.5" stroke="currentColor" stroke-width="1.6" />
                <path
                  d="M12 7.5v5M12 16h.01"
                  stroke="currentColor"
                  stroke-width="1.8"
                  stroke-linecap="round"
                />
              </svg>
            </span>
            <strong>{{
              loginError.code === 'AUTH_EXPIRED' ? '二维码已过期' : '暂时无法获取二维码'
            }}</strong>
            <p>{{ loginError.message }}</p>
          </div>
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
            <p aria-live="polite">{{ loginStarting ? '正在生成二维码…' : '暂未获取二维码' }}</p>
          </template>
        </div>

        <p v-if="login" aria-live="polite" class="qr-status">{{ loginStatusText }}</p>

        <div class="login-qr-actions">
          <template v-if="login">
            <n-button secondary block :disabled="loginStarting" @click="refreshQr">
              刷新二维码
            </n-button>
            <n-button quaternary block @click="cancelLoginAndLeave">取消登录</n-button>
          </template>
          <n-button
            v-else-if="!loginStarting"
            :type="loginError ? 'primary' : 'default'"
            :secondary="!loginError"
            block
            @click="startLoginFlow"
          >
            {{ loginError ? '重新获取二维码' : '重新生成二维码' }}
          </n-button>
        </div>
      </div>
    </section>
  </main>
</template>

<style lang="less" scoped>
@import './login.less';
</style>
