<script setup lang="ts">
import { useRouter } from 'vue-router'
import { useSession } from '../composables/useSession'

const router = useRouter()
const {
  bootstrap,
  appIdInput,
  savingAppId,
  settingsError,
  authenticated,
  saveAppIdHandler,
  cancelAppIdEdit,
  enterPreviewMode
} = useSession()

function onCancel() {
  cancelAppIdEdit()
  if (!authenticated.value) {
    void router.push({ name: 'login' })
  }
}

function onPreviewUi() {
  enterPreviewMode()
  void router.push({ name: 'files' })
}
</script>

<template>
  <main class="state-page">
    <section class="panel setup-panel">
      <p class="eyebrow">首次设置</p>
      <h2>填入你自己的 app_id。</h2>
      <p class="muted">
        本应用不内置任何默认 app_id。填写后，它只会提交给 115 官方开放平台，
        用于发起扫码授权请求。
      </p>
      <form class="setup-form" @submit.prevent="saveAppIdHandler">
        <label for="app-id">app_id</label>
        <input
          id="app-id"
          v-model="appIdInput"
          type="text"
          autocomplete="off"
          spellcheck="false"
          placeholder="请输入你自己的开放平台 app_id"
          :disabled="savingAppId"
        />
        <p v-if="settingsError" class="error-banner">{{ settingsError.message }}</p>
        <div class="form-actions">
          <button type="submit" class="button" :disabled="savingAppId">
            {{ savingAppId ? '正在保存…' : '保存并继续' }}
          </button>
          <button
            type="button"
            class="button button--ghost"
            :disabled="savingAppId"
            @click="onPreviewUi"
          >
            先预览界面
          </button>
          <button
            v-if="bootstrap?.appIdConfigured"
            type="button"
            class="button button--ghost"
            :disabled="savingAppId"
            @click="onCancel"
          >
            取消
          </button>
        </div>
      </form>
      <p class="hint">
        app_id 不是 token，但仍不会写入前端存储或任何任务文件。也可先预览主界面：进入后可通过左侧菜单切换主页 / 云下载 / 分享 / 回收站 / 传输 / 设置查看空态布局；预览不会登录，也不会调用 115 接口。
      </p>
    </section>
  </main>
</template>
