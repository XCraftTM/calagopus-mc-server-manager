import getFileUploadUrl from '@/api/server/files/getFileUploadUrl.ts';
import { headUploadOffset, patchUploadChunk, withFileParam } from '@/api/server/files/resumableUpload.ts';

/** Same chunk size as the panel's file manager. */
const CHUNK = 95 * 1024 * 1024;

/**
 * Uploads a file into a server folder with the panel's resumable upload (needs the file
 * permission). Returns the file name it got (a plain name: the server picks the folder).
 */
export async function uploadToServer(
  server: string,
  directory: string,
  file: File,
  onProgress: (percent: number) => void,
  signal: AbortSignal,
): Promise<string> {
  const remote = file.name.replace(/[/\\]/g, '_').replace(/^\.+/, '');
  const url = withFileParam((await getFileUploadUrl(server, directory)).url, remote);
  let offset = await headUploadOffset(url, signal).catch(() => 0);
  if (offset > file.size) offset = 0;
  while (true) {
    const end = Math.min(offset + CHUNK, file.size);
    const last = end >= file.size;
    const start = offset;
    offset = await patchUploadChunk(url, file.slice(start, end), start, file.size, last, signal, (e) =>
      onProgress(Math.round(((start + (e.loaded ?? 0)) / Math.max(file.size, 1)) * 100)),
    );
    if (last) break;
  }
  return remote;
}
