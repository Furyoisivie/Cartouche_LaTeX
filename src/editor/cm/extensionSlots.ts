// SPDX-License-Identifier: GPL-3.0-or-later
// Points d'extension v1 (3.7). Compartiments vides au MVP.
//
// Priorité clavier documentée pour Tab : ghost text (v1) > complétion > champ de snippet > indentation.
// Le compartiment `ghostText` recevra en v1 un keymap de priorité `Prec.highest` qui ne consomme Tab que si
// une suggestion est visible ; sinon la touche continue vers la complétion, puis l'indentation.
import { Compartment } from '@codemirror/state';

export const ghostText = new Compartment();
export const inlineEdit = new Compartment();
/** Diff en ligne (DiffController) */
export const diffSlot = new Compartment();
/** Lecture seule pendant un diff ou pour un fichier en lecture seule */
export const readOnlySlot = new Compartment();
export const wrapSlot = new Compartment();
export const tabSlot = new Compartment();
export const languageSlot = new Compartment();
