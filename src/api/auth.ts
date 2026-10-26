import { invoke } from '@tauri-apps/api/core'
import type { Bootstrap } from './bootstrap'

export interface LoginChallenge {
  loginId: number
  qrDataUrl: string
}

export type LoginStatus = 'waiting' | 'scanned' | 'authenticated'

export interface UserInfo {
  userId: string
  userName: string | null
  spaceUsed: number | null
  spaceTotal: number | null
  vipLevelName: string | null
}

export function startLogin(): Promise<LoginChallenge> {
  return invoke<LoginChallenge>('start_login')
}

export function pollLogin(loginId: number): Promise<LoginStatus> {
  return invoke<LoginStatus>('poll_login', { loginId })
}

export function cancelLogin(loginId: number): Promise<void> {
  return invoke<void>('cancel_login', { loginId })
}

export function logout(): Promise<Bootstrap> {
  return invoke<Bootstrap>('logout')
}

export function fetchUserInfo(): Promise<UserInfo> {
  return invoke<UserInfo>('user_info')
}
