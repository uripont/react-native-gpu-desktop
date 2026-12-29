// The downloads and uploads of expo-file-system. The bytes stay in the
// host: a response is a Blob written to a file, and a request's body is the
// name of one.
import { TurboModuleRegistry } from 'react-native';

const MULTIPART = 1;

/** Sends a request. `setup` gets it first, to follow or abort it. */
function request(method, url, { headers = {}, body, responseType = 'text', setup } = {}) {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    xhr.open(method, url);
    xhr.responseType = responseType;
    for (const [name, value] of Object.entries(headers)) xhr.setRequestHeader(name, value);
    xhr.onload = () => resolve(xhr);
    xhr.onerror = () => reject(new Error(`${url}: ${xhr._response || 'the request failed'}`));
    xhr.onabort = () => {
      const error = new Error('The operation was aborted.');
      error.name = 'AbortError';
      reject(error);
    };
    setup?.(xhr);
    xhr.send(body);
  });
}

function resultOf(xhr) {
  const lines = xhr.getAllResponseHeaders().split('\r\n').filter(Boolean);
  return {
    status: xhr.status,
    headers: Object.fromEntries(lines.map((line) => line.split(/: ?(.*)/s, 2))),
    mimeType: xhr.getResponseHeader('content-type')?.split(';')[0].trim() ?? null,
  };
}

/** Writes what `url` answers to `target(result)`; an answer that is an error too. */
export async function download(url, target, { headers, onProgress, setup } = {}) {
  const xhr = await request('GET', url, {
    headers,
    responseType: 'blob',
    setup(started) {
      if (onProgress) started.onprogress = (e) => onProgress(e.loaded, e.lengthComputable ? e.total : -1);
      setup?.(started);
    },
  });
  const result = resultOf(xhr);
  const uri = target(result);
  TurboModuleRegistry.getEnforcing('RNGPUFiles').writeBlob(uri, xhr.response.data);
  xhr.response.close();
  return { ...result, uri };
}

export async function upload(url, uri, options, { onProgress, setup } = {}) {
  const { httpMethod = 'POST', uploadType, headers, fieldName, mimeType, parameters = {} } = options;
  const name = decodeURIComponent(uri.slice(uri.lastIndexOf('/') + 1));
  let body = { uri };
  if (uploadType === MULTIPART) {
    const type = mimeType ?? TurboModuleRegistry.getEnforcing('RNGPUFiles').mimeType(uri) ?? 'application/octet-stream';
    body = new FormData();
    for (const [key, value] of Object.entries(parameters)) body.append(key, value);
    body.append(fieldName ?? name, { uri, name, type });
  }
  const xhr = await request(httpMethod, url, {
    headers,
    body,
    setup(started) {
      if (onProgress) started.upload.onprogress = (e) => onProgress(e.loaded, e.total);
      setup?.(started);
    },
  });
  return { ...resultOf(xhr), body: xhr.responseText };
}
