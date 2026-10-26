<script setup lang="ts">
import { NButton, NCheckbox, NDropdown, NInput, NModal, NSpin, NSwitch } from 'naive-ui'
import { useCloudDownloadPage } from '../composables/useCloudDownloadPage'
import ListEmptyState from '../components/ListEmptyState.vue'

const {
  openAddModal,
  onAddMenuSelect,
  closeAddModal,
  onAddModalClosed,
  refreshAll,
  loadTasks,
  statusLabel,
  submitUrls,
  clearTorrentPreview,
  toggleTorrentFile,
  toggleTorrentSelectAll,
  previewBtFromCloud,
  previewBtFromLocal,
  confirmTorrentAdd,
  pickTxtLinks,
  openFolderPicker,
  enterFolderPickerDir,
  goFolderPickerPath,
  confirmFolderPicker,
  requestDeleteSelected,
  requestClear,
  onRowContextMenu,
  onCtxMenuSelect,
  ctxMenuShow,
  ctxMenuX,
  ctxMenuY,
  onCtxMenuShowUpdate,
  onEmptyContextMenu,
  selectedTasks,
  rowChecked,
  toggleSelected,
  selectAllPage,
  invertSelection,
  clearSelection,
  tasks,
  page,
  pageCount,
  count,
  hasMore,
  loading,
  listError,
  quotaError,
  urlInput,
  wpPathId,
  writing,
  writeError,
  addOutcomes,
  torrentFileId,
  btResult,
  torrentLocalOutcomes,
  torrentPreview,
  torrentPreviewSource,
  torrentWanted,
  previewingTorrent,
  quotaLabel,
  loggedOut,
  torrentWantedCount,
  torrentAllSelected,
  torrentWantedSize,
  addMenuOptions,
  addModalOpen,
  addMode,
  compactMode,
  dropActive,
  txtCreateFolder,
  txtSourceName,
  folderPickerOpen,
  folderPickerPath,
  folderPickerDirs,
  folderPickerLoading,
  folderPickerError,
  folderPickerHasMore,
  loadMoreFolderPicker,
  retryFolderPicker,
  goFolderPickerRoot,
  onFolderPickerClosed,
  folderPickerCurrentName,
  ctxMenuOptions,
  formatBytes,
  formatDate
} = useCloudDownloadPage()
</script>

<template>
  <main class="files-page">
    <header class="files-title-row">
      <h1>云下载</h1>
      <span v-if="quotaLabel" class="files-title-caption">{{ quotaLabel }}</span>
      <span v-else-if="quotaError" class="files-title-caption">配额：{{ quotaError.message }}</span>
      <div class="files-crumbs-tools">
        <button
          type="button"
          class="files-tool-btn is-icon"
          :disabled="loading || writing || loggedOut"
          title="刷新"
          @click="refreshAll"
        >
          <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path
              d="M19 12a7 7 0 1 1-2.05-4.95M19 4v3.5h-3.5"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>
        <div class="cloud-add-split">
          <n-button type="primary" :disabled="loggedOut" @click="openAddModal('urls')">
            <span class="primary-btn-content">
              <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
                <path
                  d="M7.5 18h9a4 4 0 0 0 .4-8 5.5 5.5 0 0 0-10.5 1.6A3.5 3.5 0 0 0 7.5 18Z"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linejoin="round"
                />
                <path
                  d="M12 10v5m0 0 2.2-2.2M12 15l-2.2-2.2"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                />
              </svg>
              云下载
            </span>
          </n-button>
          <n-dropdown trigger="click" :options="addMenuOptions" @select="onAddMenuSelect">
            <button
              type="button"
              class="cloud-add-caret"
              :disabled="loggedOut"
              title="更多添加方式"
              aria-label="更多添加方式"
            >
              <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
                <path
                  d="m7 10 5 5 5-5"
                  stroke="currentColor"
                  stroke-width="1.8"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                />
              </svg>
            </button>
          </n-dropdown>
        </div>
      </div>
    </header>

    <section class="files-actions files-actions--plain" aria-label="云下载操作">
      <button
        type="button"
        class="files-action"
        :disabled="writing || selectedTasks.length === 0"
        @click="requestDeleteSelected(false)"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M9 4h6m-8 3h10m-1.2 0-.8 12.2a1.5 1.5 0 0 1-1.5 1.4H9.5a1.5 1.5 0 0 1-1.5-1.4L7.2 7"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        删除任务…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || selectedTasks.length === 0"
        @click="requestDeleteSelected(true)"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M9 4h6m-8 3h10M7 7l-.7 11.3a1.6 1.6 0 0 0 1.6 1.7h8.2a1.6 1.6 0 0 0 1.6-1.7L17 7m-10 0 2-3h6l2 3"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        删除任务并删源文件…
      </button>

      <span class="files-action-divider" />

      <button
        type="button"
        class="files-action"
        :disabled="writing || loggedOut"
        @click="requestClear('done')"
      >
        清空已完成…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || loggedOut"
        @click="requestClear('failed')"
      >
        清空失败…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || loggedOut"
        @click="requestClear('inProgress')"
      >
        清空进行中…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || loggedOut"
        @click="requestClear('all')"
      >
        清空全部…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || loggedOut"
        @click="requestClear('doneWithFile')"
      >
        清空已完成（含源文件）…
      </button>
      <button
        type="button"
        class="files-action"
        :disabled="writing || loggedOut"
        @click="requestClear('allWithFile')"
      >
        清空全部（含源文件）…
      </button>
    </section>

    <p v-if="writeError && !addModalOpen" class="error-banner">{{ writeError.message }}</p>

    <p v-if="listError" class="error-banner">
      {{ listError.message }}
      <n-button text type="primary" @click="loadTasks(1)">重试</n-button>
    </p>

    <section class="files-table-wrap">
      <n-spin :show="loading">
        <div v-if="tasks.length" class="files-table-scroll" @contextmenu="onEmptyContextMenu">
          <table class="files-table">
            <thead>
              <tr>
                <th style="width: 40px"></th>
                <th>文件名</th>
                <th class="files-cell-center" style="width: 88px">状态</th>
                <th class="files-cell-center" style="width: 72px">进度</th>
                <th class="files-cell-center" style="width: 104px">大小</th>
                <th class="files-cell-center" style="width: 140px">添加时间</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="task in tasks"
                :key="task.infoHash"
                :class="{ 'is-selected': rowChecked(task) }"
                @contextmenu="onRowContextMenu($event, task)"
              >
                <td @click.stop>
                  <n-checkbox
                    size="small"
                    :checked="rowChecked(task)"
                    :disabled="loading"
                    @update:checked="() => toggleSelected(task)"
                  />
                </td>
                <td>
                  <span class="files-name-stack">
                    <span class="item-name" :title="task.name">{{
                      task.name || '（未命名任务）'
                    }}</span>
                    <span v-if="task.url" class="files-name-url" :title="task.url">{{
                      task.url
                    }}</span>
                  </span>
                </td>
                <td class="files-cell-center files-cell-muted">{{ statusLabel(task.status) }}</td>
                <td class="files-cell-center files-cell-num">
                  {{ Math.floor(task.percentDone) }}%
                </td>
                <td class="files-cell-center files-cell-num">
                  {{ task.size > 0 ? formatBytes(task.size) : '—' }}
                </td>
                <td class="files-cell-center files-cell-muted files-cell-num">
                  {{ formatDate(task.addTime) }}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-else-if="loading" class="spin-placeholder" />
        <ListEmptyState
          v-else
          variant="cloud"
          :title="loggedOut ? '未登录' : '暂无云下载任务'"
          @contextmenu="onEmptyContextMenu"
        >
          <template v-if="loggedOut">登录后可添加云下载任务、查看配额与任务列表。</template>
          <template v-else>还没有添加任何云下载任务<br />点击上方按钮开始添加任务</template>
        </ListEmptyState>
      </n-spin>

      <footer class="files-bottom-bar">
        <button
          type="button"
          class="files-link-btn"
          :disabled="loading || tasks.length === 0 || loggedOut"
          @click="selectAllPage"
        >
          全选
        </button>
        <button
          type="button"
          class="files-link-btn"
          :disabled="loading || tasks.length === 0 || loggedOut"
          @click="invertSelection"
        >
          反选
        </button>
        <span class="files-count">{{
          count === 0 ? '共 0 项' : `第 ${page} / ${Math.max(pageCount, 1)} 页，共 ${count} 项`
        }}</span>
        <button
          v-if="selectedTasks.length > 0"
          type="button"
          class="files-link-btn"
          :disabled="loading"
          @click="clearSelection"
        >
          清除
        </button>
        <div class="files-bottom-right">
          <button
            type="button"
            class="page-step"
            :disabled="page <= 1 || loading || loggedOut"
            title="上一页"
            @click="loadTasks(page - 1)"
          >
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="m14 6-6 6 6 6"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </button>
          <button
            type="button"
            class="page-step"
            :disabled="!hasMore || loading || loggedOut"
            title="下一页"
            @click="loadTasks(page + 1)"
          >
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="m10 6 6 6-6 6"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </button>
        </div>
      </footer>
    </section>

    <n-modal
      v-model:show="addModalOpen"
      :mask-closable="!folderPickerOpen && !writing && !previewingTorrent"
      :close-on-esc="!folderPickerOpen && !writing && !previewingTorrent"
      @after-leave="onAddModalClosed"
    >
      <section
        class="cloud-add-modal"
        :class="{ 'is-compact': compactMode, 'is-drop-active': dropActive }"
        role="dialog"
        aria-modal="true"
        aria-label="创建云下载任务"
      >
        <header class="cloud-add-head">
          <h2>创建云下载任务</h2>
          <div class="cloud-add-head-actions">
            <label class="cloud-add-compact">
              <span>精简模式</span>
              <n-switch
                v-model:value="compactMode"
                size="small"
                :disabled="writing || previewingTorrent"
              />
            </label>
            <button
              type="button"
              class="cloud-add-close"
              :disabled="writing || previewingTorrent"
              title="关闭"
              aria-label="关闭"
              @click="closeAddModal"
            >
              <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
                <path
                  d="m6 6 12 12M18 6 6 18"
                  stroke="currentColor"
                  stroke-width="1.8"
                  stroke-linecap="round"
                />
              </svg>
            </button>
          </div>
        </header>

        <div class="cloud-add-body">
          <div
            v-if="!compactMode"
            class="cloud-add-drop"
            :class="{ 'is-active': dropActive }"
            aria-label="拖放区域"
          >
            <p class="cloud-add-drop__hint">
              {{
                dropActive
                  ? '松开以添加 .torrent 或链接 .txt'
                  : '拖放包含链接的 TXT 文件或 BT 种子文件到这里'
              }}
            </p>
            <p class="cloud-add-drop__or">或者</p>
            <div class="cloud-add-drop-actions">
              <button
                type="button"
                class="files-link-btn"
                :disabled="writing || previewingTorrent || loggedOut"
                @click="pickTxtLinks"
              >
                浏览 TXT 文件
              </button>
              <span class="muted">/</span>
              <button
                type="button"
                class="files-link-btn"
                :disabled="writing || previewingTorrent || loggedOut"
                @click="previewBtFromLocal"
              >
                浏览种子文件
              </button>
            </div>
          </div>

          <label v-if="!compactMode || addMode === 'urls'" class="cloud-add-label">
            <span>下载链接</span>
            <n-input
              v-model:value="urlInput"
              type="textarea"
              :rows="compactMode ? 4 : 7"
              :disabled="writing || loggedOut"
              placeholder="支持 HTTP、HTTPS、FTP、磁力链接和电驴链接格式，通过换行可一次性添加多条链接！"
            />
          </label>

          <div class="cloud-add-folder">
            <span>保存目录</span>
            <div class="cloud-add-folder-row">
              <n-input
                v-model:value="wpPathId"
                inputmode="numeric"
                :disabled="writing || loggedOut"
                placeholder="0（根目录）"
              />
              <n-button secondary :disabled="writing || loggedOut" @click="openFolderPicker">
                修改…
              </n-button>
            </div>
          </div>

          <label v-if="txtSourceName" class="cloud-add-txt-opt">
            <n-checkbox v-model:checked="txtCreateFolder" :disabled="writing || loggedOut">
              用 TXT「{{ txtSourceName }}」在保存目录下新建文件夹
            </n-checkbox>
          </label>

          <template v-if="addMode === 'bt'">
            <section class="cloud-add-bt" aria-label="添加 BT 种子任务">
              <p class="hint">本地 .torrent 会先上传到保存目录</p>
              <label class="cloud-add-label">
                <span>网盘种子文件 ID</span>
                <n-input
                  v-model:value="torrentFileId"
                  inputmode="numeric"
                  :disabled="writing || previewingTorrent || loggedOut"
                  placeholder="云盘中 .torrent 的文件 ID"
                />
              </label>
              <div class="cloud-add-bt-actions">
                <n-button
                  type="primary"
                  secondary
                  :disabled="writing || previewingTorrent || loggedOut || !torrentFileId.trim()"
                  @click="previewBtFromCloud"
                >
                  {{ previewingTorrent ? '正在解析…' : '解析云盘种子' }}
                </n-button>
                <n-button
                  secondary
                  :disabled="writing || previewingTorrent || loggedOut"
                  @click="previewBtFromLocal"
                >
                  选择本地 .torrent…
                </n-button>
              </div>
            </section>

            <div v-if="torrentPreview" class="torrent-preview" aria-label="种子文件列表">
              <header class="torrent-preview__head">
                <div>
                  <strong>{{ torrentPreview.torrentName || '未命名种子' }}</strong>
                  <p class="muted">
                    共 {{ torrentPreview.fileCount }} 个文件 ·
                    {{ torrentPreview.fileSize > 0 ? formatBytes(torrentPreview.fileSize) : '—' }}
                    <template v-if="torrentPreviewSource?.kind === 'local'">
                      · 本地已暂存
                    </template>
                  </p>
                </div>
                <div class="form-actions">
                  <n-button secondary size="small" :disabled="writing" @click="clearTorrentPreview">
                    取消
                  </n-button>
                </div>
              </header>
              <p class="hint">
                已选 {{ torrentWantedCount }} 项
                <template v-if="torrentWantedSize > 0">
                  · {{ formatBytes(torrentWantedSize) }}
                </template>
              </p>
              <div class="torrent-preview__toolbar">
                <n-checkbox
                  class="torrent-preview__all"
                  :checked="torrentAllSelected"
                  :disabled="writing"
                  @update:checked="toggleTorrentSelectAll"
                >
                  全选
                </n-checkbox>
              </div>
              <ul class="torrent-file-list">
                <li v-for="file in torrentPreview.files" :key="file.index">
                  <label>
                    <n-checkbox
                      :checked="torrentWanted.has(file.index)"
                      :disabled="writing"
                      @update:checked="() => toggleTorrentFile(file.index)"
                    />
                    <span class="torrent-file-list__name">{{
                      file.path || `文件 #${file.index + 1}`
                    }}</span>
                    <span class="muted numeric">{{
                      file.size > 0 ? formatBytes(file.size) : '—'
                    }}</span>
                  </label>
                </li>
              </ul>
            </div>
          </template>

          <p v-if="writeError" class="error-banner">{{ writeError.message }}</p>
          <ul v-if="addOutcomes?.length" class="batch-failure-list" aria-label="链接添加结果">
            <li v-for="(outcome, index) in addOutcomes" :key="`${outcome.url}-${index}`">
              <span class="batch-failure-name">{{ outcome.ok ? '成功' : '失败' }}</span>
              <span class="muted">{{ outcome.url || '（未返回链接）' }}</span>
            </li>
          </ul>
          <p v-if="btResult" class="hint">
            已添加「{{ btResult.torrentName || btResult.infoHash }}」（{{ btResult.fileCount }}
            个文件）
          </p>
          <ul
            v-if="torrentLocalOutcomes?.length"
            class="batch-failure-list"
            aria-label="种子添加结果"
          >
            <li v-for="(outcome, index) in torrentLocalOutcomes" :key="`${outcome.path}-${index}`">
              <span class="batch-failure-name">{{ outcome.ok ? '成功' : '失败' }}</span>
              <span class="muted">{{
                outcome.result?.torrentName || outcome.path.split(/[/\\]/).pop() || outcome.path
              }}</span>
              <span v-if="outcome.error" class="muted"> — {{ outcome.error.message }}</span>
            </li>
          </ul>
        </div>

        <footer class="cloud-add-foot">
          <button
            type="button"
            class="files-link-btn cloud-add-bt-link"
            :disabled="writing || previewingTorrent"
            @click="addMode = addMode === 'bt' ? 'urls' : 'bt'"
          >
            {{ addMode === 'bt' ? '收起 BT 种子' : '添加 BT 种子' }}
          </button>
          <span v-if="quotaLabel" class="files-count">{{ quotaLabel }}</span>
          <span v-else-if="quotaError" class="files-count">配额：{{ quotaError.message }}</span>
          <div class="cloud-add-actions">
            <n-button
              v-if="addMode === 'urls'"
              type="primary"
              :disabled="writing || loggedOut || !urlInput.trim()"
              @click="submitUrls"
            >
              {{ writing ? '正在创建…' : '立即创建' }}
            </n-button>
            <n-button
              v-else
              type="primary"
              :disabled="writing || loggedOut || torrentWantedCount === 0"
              @click="confirmTorrentAdd"
            >
              {{ writing ? '正在创建…' : '立即创建' }}
            </n-button>
          </div>
        </footer>
      </section>
    </n-modal>

    <n-modal
      v-model:show="folderPickerOpen"
      :z-index="3000"
      :mask-closable="!folderPickerLoading"
      :close-on-esc="!folderPickerLoading"
      @after-leave="onFolderPickerClosed"
    >
      <section
        class="folder-picker-dialog"
        role="dialog"
        aria-modal="true"
        aria-label="选择保存目录"
      >
        <header class="folder-picker-dialog__head">
          <h2>选择保存目录</h2>
          <button
            type="button"
            class="cloud-add-close"
            :disabled="folderPickerLoading"
            title="关闭"
            aria-label="关闭"
            @click="folderPickerOpen = false"
          >
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="m6 6 12 12M18 6 6 18"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
              />
            </svg>
          </button>
        </header>

        <nav class="folder-picker-dialog__crumbs" aria-label="目录路径">
          <template v-for="(item, index) in folderPickerPath" :key="`${item.id}-${index}`">
            <span v-if="index > 0" class="folder-picker-dialog__sep" aria-hidden="true">/</span>
            <button
              type="button"
              class="files-link-btn"
              :disabled="folderPickerLoading"
              @click="goFolderPickerPath(item)"
            >
              {{ item.name || item.id }}
            </button>
          </template>
        </nav>

        <div class="folder-picker-dialog__body">
          <div v-if="folderPickerError" class="folder-picker-dialog__error">
            <p class="error-banner">{{ folderPickerError.message }}</p>
            <div class="folder-picker-dialog__error-actions">
              <n-button size="small" secondary @click="retryFolderPicker">重试</n-button>
              <n-button size="small" secondary @click="goFolderPickerRoot">回到根目录</n-button>
            </div>
          </div>

          <n-spin :show="folderPickerLoading">
            <ul v-if="folderPickerDirs.length" class="folder-picker-dialog__list">
              <li v-for="dir in folderPickerDirs" :key="dir.id">
                <button
                  type="button"
                  class="folder-picker-dialog__item"
                  :disabled="folderPickerLoading"
                  @click="enterFolderPickerDir(dir)"
                >
                  <svg
                    class="folder-picker-dialog__icon"
                    viewBox="0 0 24 24"
                    fill="none"
                    aria-hidden="true"
                  >
                    <path
                      d="M3 7.2A1.7 1.7 0 0 1 4.7 5.5h4l2 2.2h8.6A1.7 1.7 0 0 1 21 9.4v8a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 17.4V7.2Z"
                      stroke="currentColor"
                      stroke-width="1.6"
                      stroke-linejoin="round"
                    />
                  </svg>
                  <span>{{ dir.name }}</span>
                </button>
              </li>
            </ul>
            <p
              v-else-if="!folderPickerLoading && !folderPickerError"
              class="folder-picker-dialog__empty muted"
            >
              {{ folderPickerHasMore ? '当前页没有子文件夹，可继续加载' : '此目录下没有子文件夹' }}
            </p>
          </n-spin>

          <div v-if="folderPickerHasMore && !folderPickerError" class="folder-picker-dialog__more">
            <n-button
              size="small"
              secondary
              :disabled="folderPickerLoading"
              @click="loadMoreFolderPicker"
            >
              {{ folderPickerLoading ? '加载中…' : '加载更多' }}
            </n-button>
          </div>
        </div>

        <footer class="folder-picker-dialog__foot">
          <span class="muted">当前：{{ folderPickerCurrentName }}</span>
          <div class="folder-picker-dialog__actions">
            <n-button secondary @click="folderPickerOpen = false">取消</n-button>
            <n-button
              type="primary"
              :disabled="folderPickerLoading || !!folderPickerError"
              @click="confirmFolderPicker"
            >
              使用此目录
            </n-button>
          </div>
        </footer>
      </section>
    </n-modal>

    <n-dropdown
      placement="bottom-start"
      trigger="manual"
      :x="ctxMenuX"
      :y="ctxMenuY"
      :show="ctxMenuShow"
      :options="ctxMenuOptions"
      @select="onCtxMenuSelect"
      @update:show="onCtxMenuShowUpdate"
    />
  </main>
</template>
