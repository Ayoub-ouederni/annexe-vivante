// The sessions of this browser. Their keys are worthless outside the test network.

import type { SavedSession } from '../lib/session';

const FOLDER = 'live-schedule/';
const FILM = `${FOLDER}film`;

export function savedSession(address: string): SavedSession | null {
  try {
    return JSON.parse(localStorage.getItem(FOLDER + address) ?? 'null');
  } catch {
    return null;
  }
}

/** `false` if this browser keeps nothing, as in some private windows. */
export function saveSession(session: SavedSession, isFilm = false): boolean {
  try {
    localStorage.setItem(FOLDER + session.schedule, JSON.stringify(session));
    if (isFilm) localStorage.setItem(FILM, session.schedule);
    return true;
  } catch {
    return false;
  }
}

export function savedFilm(): SavedSession | null {
  try {
    return savedSession(localStorage.getItem(FILM) ?? '');
  } catch {
    return null;
  }
}

export function forgetFilm() {
  try {
    localStorage.removeItem(FILM);
  } catch {
    // Nothing was kept.
  }
}
