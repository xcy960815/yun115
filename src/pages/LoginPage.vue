<script setup lang="ts">
import { NButton } from 'naive-ui'
import { useRouter } from 'vue-router'
import { useSession } from '../composables/useSession'
import styles from '../styles/login.module.css'
import sharedStyles from '../styles/shared.module.css'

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
  <main :class="[sharedStyles['state-page'], styles['login-page']]">
    <section aria-labelledby="login-title" :class="[sharedStyles['panel'], styles['login-card']]">
      <div :class="styles['login-qr-column']">
        <div :class="[styles['login-qr-box'], login ? styles['is-live'] : undefined]">
          <img v-if="login" :src="login.qrDataUrl" alt="登录二维码" :class="styles['qr-image']" />
          <template v-else>
            <svg
              viewBox="0 0 96 96"
              fill="none"
              aria-hidden="true"
              :class="styles['login-qr-placeholder']"
            >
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

        <p v-if="login" aria-live="polite" :class="styles['qr-status']">{{ loginStatusText }}</p>

        <div :class="styles['login-qr-actions']">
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

        <p
          v-if="loginError"
          role="alert"
          :class="[sharedStyles['error-banner'], styles['login-error']]"
        >
          {{ loginError.message }}
        </p>

        <p :class="styles['login-qr-hint']">
          二维码由 Rust 主进程在本机生成，扫码内容不会传给页面。
        </p>
      </div>

      <div :class="styles['login-copy']">
        <p :class="sharedStyles['eyebrow']">115 开放平台</p>
        <h1 id="login-title">扫码登录</h1>
        <p :class="styles['login-lead']">使用 115 手机客户端扫描二维码，确认后即可进入云盘。</p>

        <ol :class="styles['login-steps']">
          <li>
            <span :class="styles['login-step-index']">1</span>
            <div>
              <strong>打开手机客户端</strong>
              <p>在 115 手机客户端中选择「扫一扫」。</p>
            </div>
          </li>
          <li>
            <span :class="styles['login-step-index']">2</span>
            <div>
              <strong>扫描左侧二维码</strong>
              <p>扫描后请在手机上确认本次登录。</p>
            </div>
          </li>
          <li>
            <span :class="styles['login-step-index']">3</span>
            <div>
              <strong>完成授权</strong>
              <p>授权后的 token 只写入系统钥匙串。</p>
            </div>
          </li>
        </ol>

        <div :class="styles['login-app-row']">
          <span :class="styles['login-app-label']">当前 app_id</span>
          <code :class="[sharedStyles['settings-code'], styles['login-app-id']]">{{
            bootstrap?.appId
          }}</code>
          <n-button text type="primary" size="small" @click="onEditAppId">更换</n-button>
        </div>

        <ul :class="styles['login-privacy']">
          <li>仅调用 115 官方开放平台接口。</li>
          <li>token 与刷新凭证只保存在 Rust 与系统钥匙串。</li>
          <li>页面只接收二维码图片和展示字段。</li>
        </ul>
      </div>
    </section>
  </main>
</template>
