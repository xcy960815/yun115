import pluginVue from 'eslint-plugin-vue'
import vueTsEslintConfig from '@vue/eslint-config-typescript'
import skipFormatting from '@vue/eslint-config-prettier/skip-formatting'

export default [
  {
    name: 'app/files-to-lint',
    files: ['**/*.{ts,mts,tsx,vue}']
  },

  {
    name: 'app/files-to-ignore',
    ignores: [
      '**/dist/**',
      '**/dist-ssr/**',
      '**/coverage/**',
      '**/src-tauri/**',
      '**/target/**',
      '**/docs/archive/**'
    ]
  },

  ...pluginVue.configs['flat/essential'],
  ...vueTsEslintConfig(),
  skipFormatting,
  // Folder + index.vue SFCs: the folder name (FilesPage, AppSidebar, …) is the multi-word identity.
  {
    name: 'app/folder-index-sfc',
    files: ['**/pages/**/index.vue', '**/components/**/index.vue', '**/layouts/**/index.vue'],
    rules: {
      'vue/multi-word-component-names': 'off'
    }
  }
]
