import { invoke } from '@tauri-apps/api/core';
import { createAccountSession } from './account-session';
export const accountSession = createAccountSession(invoke);
