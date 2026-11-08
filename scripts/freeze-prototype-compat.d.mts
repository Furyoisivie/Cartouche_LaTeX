// SPDX-License-Identifier: GPL-3.0-or-later
import type { Plugin } from 'vite';
export declare const PROTO_NAMES: string[];
export declare function rewriteProtoAssignments(code: string): string | null;
export declare function countProtoAssignments(code: string): number;
export declare function freezePrototypeCompat(): Plugin;
