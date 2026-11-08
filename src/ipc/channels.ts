// SPDX-License-Identifier: GPL-3.0-or-later
// Canaux ordonnés propres à une requête : sortie PTY et flux de chat (3.4.6).
import { backend, type ChannelLike } from './transport';
import type { ChatStreamEvent, PtyData } from './types';

export async function ptyChannel(onData: (d: PtyData) => void): Promise<ChannelLike<PtyData>> {
  return (await backend()).channel<PtyData>(onData);
}

export async function chatChannel(onEvent: (e: ChatStreamEvent) => void): Promise<ChannelLike<ChatStreamEvent>> {
  return (await backend()).channel<ChatStreamEvent>(onEvent);
}

/** Convertit un message PTY (binaire nominal, chaîne en repli TRM-02) en octets pour xterm.js. */
export function ptyDataToBytes(d: PtyData): Uint8Array | string {
  if (typeof d === 'string') return d;
  if (d instanceof ArrayBuffer) return new Uint8Array(d);
  // Tauri peut livrer un tableau de nombres selon la version : on l'accepte aussi.
  if (Array.isArray(d)) return new Uint8Array(d as number[]);
  return new Uint8Array(d as ArrayBuffer);
}
