import type { ServerResponse } from 'node:http';

export function answer(path: string, response: ServerResponse): Promise<boolean>;
