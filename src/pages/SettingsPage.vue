<script setup lang="ts">
import { NButton, NInput, NInputNumber, NSpin, NSwitch } from 'naive-ui'
import { useSettingsPage } from '../composables/useSettingsPage'
import styles from '../styles/settings.module.css'
import filesStyles from '../styles/files.module.css'
import sharedStyles from '../styles/shared.module.css'

const {
  openSearchResult,
  loadUserInfo,
  bootstrap,
  appIdInput,
  savingAppId,
  settingsError,
  configured,
  authenticated,
  beginAppIdEdit,
  cancelAppIdEdit,
  saveAppIdHandler,
  downloadConcurrencyInput,
  downloadRateLimitInput,
  closeToTrayInput,
  savingDownloadSettings,
  downloadSettingsError,
  saveDownloadSettingsFlow,
  clearSettingsSearch,
  checkingUpdate,
  updateCheckNote,
  checkForUpdates,
  router,
  activeTab,
  searching,
  tabTitle,
  showAppIdForm,
  userInfo,
  userInfoLoading,
  userInfoError,
  spaceLabel,
  displayName,
  appVersionLabel,
  categoryLabels,
  searchResults
} = useSettingsPage()
</script>

<template>
  <main
    :class="[
      filesStyles['files-page'],
      styles['settings-page'],
      searching ? styles['is-searching'] : undefined
    ]"
  >
    <header v-if="!searching" role="tablist" aria-label="设置分类" :class="styles['settings-tabs']">
      <button
        type="button"
        role="tab"
        :aria-selected="activeTab === 'account'"
        @click="activeTab = 'account'"
        :class="[styles['settings-tab'], activeTab === 'account' ? styles['is-active'] : undefined]"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <circle cx="12" cy="8" r="3.2" stroke="currentColor" stroke-width="1.7" />
          <path
            d="M5.5 19c.8-3.2 3.3-5 6.5-5s5.7 1.8 6.5 5"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
          />
        </svg>
        账号
      </button>
      <button
        type="button"
        role="tab"
        :aria-selected="activeTab === 'transfer'"
        @click="activeTab = 'transfer'"
        :class="[
          styles['settings-tab'],
          activeTab === 'transfer' ? styles['is-active'] : undefined
        ]"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M8 4v16m0 0-3-3m3 3 3-3M16 20V4m0 0-3 3m3-3 3 3"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        传输设置
      </button>
      <button
        type="button"
        role="tab"
        :aria-selected="activeTab === 'app'"
        @click="activeTab = 'app'"
        :class="[styles['settings-tab'], activeTab === 'app' ? styles['is-active'] : undefined]"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <circle cx="8.5" cy="15.5" r="3.5" stroke="currentColor" stroke-width="1.7" />
          <path
            d="M11 13 19 5m-3 0h3v3"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        开放平台
      </button>
    </header>

    <div :class="[filesStyles['files-title-row'], styles['settings-title-row']]">
      <h1>{{ tabTitle }}</h1>
      <span v-if="searching" aria-live="polite" :class="styles['settings-search-count']">
        {{ searchResults.length }} 个结果
      </span>
      <n-button
        v-else-if="activeTab === 'account' && authenticated"
        text
        type="primary"
        size="small"
        :loading="userInfoLoading"
        :disabled="userInfoLoading"
        @click="loadUserInfo"
      >
        {{ userInfoLoading ? '正在刷新…' : '刷新' }}
      </n-button>
    </div>

    <template v-if="searching">
      <div v-if="searchResults.length" :class="styles['settings-search-list']">
        <button
          v-for="result in searchResults"
          :key="result.id"
          type="button"
          @click="openSearchResult(result)"
          :class="styles['settings-search-result']"
        >
          <span :class="styles['settings-search-category']">{{ categoryLabels[result.tab] }}</span>
          <span :class="styles['settings-search-copy']">
            <strong>{{ result.title }}</strong>
            <span :class="styles['settings-search-description']">{{ result.description }}</span>
          </span>
          <svg
            viewBox="0 0 24 24"
            fill="none"
            aria-hidden="true"
            :class="styles['settings-search-chevron']"
          >
            <path
              d="m9 6 6 6-6 6"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>
      </div>

      <div v-else :class="styles['settings-list']">
        <div :class="[styles['settings-row'], styles['settings-search-empty']]">
          <span aria-hidden="true" :class="styles['settings-row-icon']">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="10.5" cy="10.5" r="5.5" stroke="currentColor" stroke-width="1.7" />
              <path
                d="m15 15 4 4"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
            </svg>
          </span>
          <div :class="styles['settings-row-copy']">
            <strong>没有找到匹配的设置</strong>
            <p>试试「下载」「托盘」「账号」或「app_id」。</p>
          </div>
          <div :class="styles['settings-row-control']">
            <n-button secondary size="small" @click="clearSettingsSearch">清除搜索</n-button>
          </div>
        </div>
      </div>
    </template>

    <template v-else-if="activeTab === 'account'">
      <div :class="styles['settings-list']">
        <div v-if="!authenticated" :class="styles['settings-row']">
          <span aria-hidden="true" :class="styles['settings-row-icon']">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="12" cy="8" r="3.2" stroke="currentColor" stroke-width="1.7" />
              <path
                d="M5.5 19c.8-3.2 3.3-5 6.5-5s5.7 1.8 6.5 5"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
            </svg>
          </span>
          <div :class="styles['settings-row-copy']">
            <strong>未登录</strong>
            <p>登录后可查看昵称、用户 ID、空间用量与会员等级。</p>
          </div>
          <div :class="styles['settings-row-control']">
            <n-button
              v-if="configured"
              type="primary"
              size="small"
              @click="router.push({ name: 'login' })"
            >
              登录
            </n-button>
            <n-button v-else secondary size="small" @click="activeTab = 'app'">
              配置 app_id
            </n-button>
          </div>
        </div>

        <div v-else-if="userInfoError" :class="styles['settings-row']">
          <span aria-hidden="true" :class="styles['settings-row-icon']">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="12" cy="12" r="8.5" stroke="currentColor" stroke-width="1.7" />
              <path
                d="M12 7.5v5M12 16h.01"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
            </svg>
          </span>
          <div :class="styles['settings-row-copy']">
            <strong>无法读取账号信息</strong>
            <p>{{ userInfoError.message }}</p>
          </div>
          <div :class="styles['settings-row-control']">
            <n-button secondary size="small" @click="loadUserInfo">重试</n-button>
          </div>
        </div>

        <div v-else-if="userInfoLoading && !userInfo" :class="styles['settings-row']">
          <span aria-hidden="true" :class="styles['settings-row-icon']">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="12" cy="8" r="3.2" stroke="currentColor" stroke-width="1.7" />
              <path
                d="M5.5 19c.8-3.2 3.3-5 6.5-5s5.7 1.8 6.5 5"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
            </svg>
          </span>
          <div :class="styles['settings-row-copy']">
            <strong>正在读取账号信息…</strong>
            <p>来自官方 Open API /open/user/info。</p>
          </div>
          <div :class="styles['settings-row-control']">
            <n-spin size="small" />
          </div>
        </div>

        <template v-else-if="userInfo">
          <div v-if="displayName" :class="styles['settings-row']">
            <span aria-hidden="true" :class="styles['settings-row-icon']">
              <svg viewBox="0 0 24 24" fill="none">
                <circle cx="12" cy="8" r="3.2" stroke="currentColor" stroke-width="1.7" />
                <path
                  d="M5.5 19c.8-3.2 3.3-5 6.5-5s5.7 1.8 6.5 5"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linecap="round"
                />
              </svg>
            </span>
            <div :class="styles['settings-row-copy']">
              <strong>昵称</strong>
              <p>账号显示名称。</p>
            </div>
            <div :class="styles['settings-row-control']">
              <span :class="styles['settings-value']">{{ displayName }}</span>
            </div>
          </div>

          <div :class="styles['settings-row']">
            <span aria-hidden="true" :class="styles['settings-row-icon']">
              <svg viewBox="0 0 24 24" fill="none">
                <rect
                  x="3.5"
                  y="5.5"
                  width="17"
                  height="13"
                  rx="2.5"
                  stroke="currentColor"
                  stroke-width="1.7"
                />
                <circle cx="9" cy="11" r="2" stroke="currentColor" stroke-width="1.5" />
                <path
                  d="M6 16c.6-1.4 1.6-2.1 3-2.1s2.4.7 3 2.1M14 10h4M14 14h3"
                  stroke="currentColor"
                  stroke-width="1.5"
                  stroke-linecap="round"
                />
              </svg>
            </span>
            <div :class="styles['settings-row-copy']">
              <strong>用户 ID</strong>
              <p>115 账号的唯一标识。</p>
            </div>
            <div :class="styles['settings-row-control']">
              <span :class="[styles['settings-value'], styles['settings-value--mono']]">{{
                userInfo.userId
              }}</span>
            </div>
          </div>

          <div v-if="spaceLabel" :class="styles['settings-row']">
            <span aria-hidden="true" :class="styles['settings-row-icon']">
              <svg viewBox="0 0 24 24" fill="none">
                <ellipse cx="12" cy="6.5" rx="7" ry="3" stroke="currentColor" stroke-width="1.7" />
                <path
                  d="M5 6.5v11c0 1.7 3.1 3 7 3s7-1.3 7-3v-11M5 12c0 1.7 3.1 3 7 3s7-1.3 7-3"
                  stroke="currentColor"
                  stroke-width="1.7"
                />
              </svg>
            </span>
            <div :class="styles['settings-row-copy']">
              <strong>已用 / 总空间</strong>
              <p>官方接口返回的空间用量。</p>
            </div>
            <div :class="styles['settings-row-control']">
              <span :class="styles['settings-value']">{{ spaceLabel }}</span>
            </div>
          </div>

          <div v-if="userInfo.vipLevelName" :class="styles['settings-row']">
            <span aria-hidden="true" :class="styles['settings-row-icon']">
              <svg viewBox="0 0 24 24" fill="none">
                <path
                  d="m4 7 4 4 4-6 4 6 4-4-1.5 11h-13L4 7Z"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linejoin="round"
                />
              </svg>
            </span>
            <div :class="styles['settings-row-copy']">
              <strong>会员</strong>
              <p>当前账号的会员等级。</p>
            </div>
            <div :class="styles['settings-row-control']">
              <span :class="styles['settings-value']">{{ userInfo.vipLevelName }}</span>
            </div>
          </div>

          <div :class="styles['settings-row']">
            <span aria-hidden="true" :class="styles['settings-row-icon']">
              <svg viewBox="0 0 24 24" fill="none">
                <circle cx="12" cy="12" r="8.5" stroke="currentColor" stroke-width="1.7" />
                <path
                  d="M12 11v5M12 8h.01"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linecap="round"
                />
              </svg>
            </span>
            <div :class="styles['settings-row-copy']">
              <strong>数据来源</strong>
              <p>
                官方 Open API <code>/open/user/info</code>，只读展示；未登录时不请求、不填充假数据。
              </p>
            </div>
          </div>
        </template>

        <div v-else :class="styles['settings-row']">
          <span aria-hidden="true" :class="styles['settings-row-icon']">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="12" cy="12" r="8.5" stroke="currentColor" stroke-width="1.7" />
              <path
                d="M12 11v5M12 8h.01"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
            </svg>
          </span>
          <div :class="styles['settings-row-copy']">
            <strong>暂无账号信息</strong>
            <p>可以刷新后重试，或确认当前登录状态。</p>
          </div>
          <div :class="styles['settings-row-control']">
            <n-button secondary size="small" @click="loadUserInfo">刷新</n-button>
          </div>
        </div>

        <div :class="styles['settings-row']">
          <span aria-hidden="true" :class="styles['settings-row-icon']">
            <svg viewBox="0 0 24 24" fill="none">
              <path
                d="M12 4v4m0 8v4M4 12h4m8 0h4"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
              <circle cx="12" cy="12" r="3.2" stroke="currentColor" stroke-width="1.7" />
            </svg>
          </span>
          <div :class="styles['settings-row-copy']">
            <strong>应用更新</strong>
            <p>
              当前版本 v{{
                appVersionLabel
              }}。使用内置更新器检查新版本；未配置更新端点或签名公钥时会提示原因。
            </p>
            <p v-if="updateCheckNote">{{ updateCheckNote }}</p>
          </div>
          <div :class="styles['settings-row-control']">
            <n-button
              secondary
              size="small"
              :loading="checkingUpdate"
              :disabled="checkingUpdate"
              @click="checkForUpdates"
            >
              {{ checkingUpdate ? '正在检查…' : '检查更新' }}
            </n-button>
          </div>
        </div>
      </div>
    </template>

    <template v-else-if="activeTab === 'transfer'">
      <form @submit.prevent="saveDownloadSettingsFlow" :class="styles['settings-list']">
        <div :class="styles['settings-row']">
          <span aria-hidden="true" :class="styles['settings-row-icon']">
            <svg viewBox="0 0 24 24" fill="none">
              <path
                d="m12 3 8 4.5-8 4.5-8-4.5L12 3Z"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linejoin="round"
              />
              <path
                d="m4 12 8 4.5 8-4.5M4 16.5 12 21l8-4.5"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </span>
          <div :class="styles['settings-row-copy']">
            <strong>同时下载任务数</strong>
            <p>并发范围 1–5，调整后立即生效。</p>
          </div>
          <div :class="styles['settings-row-control']">
            <n-input-number
              v-model:value="downloadConcurrencyInput"
              :min="1"
              :max="5"
              :step="1"
              :disabled="savingDownloadSettings"
              :class="styles['settings-number']"
            />
          </div>
        </div>

        <div :class="styles['settings-row']">
          <span aria-hidden="true" :class="styles['settings-row-icon']">
            <svg viewBox="0 0 24 24" fill="none">
              <path
                d="M5 18a8 8 0 1 1 14 0"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
              <path
                d="m12 14 4-4"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
              />
              <circle cx="12" cy="14" r="1" fill="currentColor" />
            </svg>
          </span>
          <div :class="styles['settings-row-copy']">
            <strong>下载速度限制</strong>
            <p>填 0 表示不限速，否则范围 128–1,048,576 KiB/s。</p>
          </div>
          <div :class="styles['settings-row-control']">
            <n-input-number
              v-model:value="downloadRateLimitInput"
              :min="0"
              :max="1048576"
              :step="1"
              :disabled="savingDownloadSettings"
              :class="styles['settings-number']"
            />
            <span :class="styles['settings-unit']">KiB/s</span>
          </div>
        </div>

        <div :class="styles['settings-row']">
          <span aria-hidden="true" :class="styles['settings-row-icon']">
            <svg viewBox="0 0 24 24" fill="none">
              <path
                d="M4 13h4l1.5 3h5L16 13h4"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
              <path
                d="M6 5h12l2 8v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-5l2-8Z"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linejoin="round"
              />
            </svg>
          </span>
          <div :class="styles['settings-row-copy']">
            <strong>关闭时最小化到托盘</strong>
            <p>开启后点窗口关闭会隐藏到菜单栏托盘，可再次打开；关闭该选项则退出应用。</p>
          </div>
          <div :class="styles['settings-row-control']">
            <n-switch v-model:value="closeToTrayInput" :disabled="savingDownloadSettings" />
          </div>
        </div>

        <div :class="styles['settings-row']">
          <span aria-hidden="true" :class="styles['settings-row-icon']">
            <svg viewBox="0 0 24 24" fill="none">
              <path
                d="M5 4h11l3 3v12a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Z"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linejoin="round"
              />
              <path
                d="M8 4v5h7V4M8 20v-6h8v6"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linejoin="round"
              />
            </svg>
          </span>
          <div :class="styles['settings-row-copy']">
            <strong>保存设置</strong>
            <p>设置立即生效并保存到本机。</p>
          </div>
          <div :class="styles['settings-row-control']">
            <n-button
              type="primary"
              size="small"
              attr-type="submit"
              :loading="savingDownloadSettings"
              :disabled="savingDownloadSettings"
            >
              {{ savingDownloadSettings ? '正在保存…' : '保存设置' }}
            </n-button>
          </div>
        </div>

        <p
          v-if="downloadSettingsError"
          :class="[sharedStyles['error-banner'], styles['settings-error']]"
        >
          {{ downloadSettingsError.message }}
        </p>
      </form>
    </template>

    <template v-else>
      <p v-if="settingsError" :class="[sharedStyles['error-banner'], styles['settings-error']]">
        {{ settingsError.message }}
      </p>

      <form
        v-if="showAppIdForm"
        @submit.prevent="saveAppIdHandler"
        :class="styles['settings-list']"
      >
        <div :class="styles['settings-row']">
          <span aria-hidden="true" :class="styles['settings-row-icon']">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="8.5" cy="15.5" r="3.5" stroke="currentColor" stroke-width="1.7" />
              <path
                d="M11 13 19 5m-3 0h3v3"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </span>
          <div :class="styles['settings-row-copy']">
            <label for="settings-app-id" :class="styles['settings-row-title']">app_id</label>
            <p>仅提交给 115 官方开放平台，用于扫码授权。不会写入任务文件或前端存储。</p>
          </div>
          <div :class="[styles['settings-row-control'], styles['settings-app-form']]">
            <n-input
              id="settings-app-id"
              v-model:value="appIdInput"
              autocomplete="off"
              spellcheck="false"
              placeholder="请输入你自己的开放平台 app_id"
              :disabled="savingAppId"
              :class="styles['settings-app-input']"
            />
            <n-button
              type="primary"
              size="small"
              attr-type="submit"
              :loading="savingAppId"
              :disabled="savingAppId"
            >
              {{ savingAppId ? '正在保存…' : '保存' }}
            </n-button>
            <n-button
              v-if="configured"
              secondary
              size="small"
              :disabled="savingAppId"
              @click="cancelAppIdEdit"
            >
              取消
            </n-button>
          </div>
        </div>
      </form>

      <div v-else :class="styles['settings-list']">
        <div :class="styles['settings-row']">
          <span aria-hidden="true" :class="styles['settings-row-icon']">
            <svg viewBox="0 0 24 24" fill="none">
              <circle cx="8.5" cy="15.5" r="3.5" stroke="currentColor" stroke-width="1.7" />
              <path
                d="M11 13 19 5m-3 0h3v3"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </span>
          <div :class="styles['settings-row-copy']">
            <strong>app_id</strong>
            <p>仅提交给 115 官方开放平台，用于扫码授权。不会写入任务文件或前端存储。</p>
          </div>
          <div :class="styles['settings-row-control']">
            <code :class="styles['settings-code']">{{ bootstrap?.appId }}</code>
            <n-button secondary size="small" @click="beginAppIdEdit">更换 app_id</n-button>
          </div>
        </div>

        <div :class="styles['settings-row']">
          <span aria-hidden="true" :class="styles['settings-row-icon']">
            <svg viewBox="0 0 24 24" fill="none">
              <path
                d="M12 3.5 19 6v5.2c0 4.2-2.8 7.3-7 9.3-4.2-2-7-5.1-7-9.3V6l7-2.5Z"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linejoin="round"
              />
              <path
                d="m9 12 2 2 4-4"
                stroke="currentColor"
                stroke-width="1.7"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </span>
          <div :class="styles['settings-row-copy']">
            <strong>扫码授权</strong>
            <p>
              授权后的 token 与刷新凭证只保存在 Rust 与系统钥匙串，页面只接收二维码图片和展示字段。
            </p>
          </div>
        </div>
      </div>
    </template>
  </main>
</template>
