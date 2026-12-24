import createClient from 'openapi-fetch';
import type { components, paths } from './schema';

export type HealthReport = components['schemas']['HealthReport'];

export interface HealthResult {
  state: 'healthy' | 'degraded' | 'unreachable';
  report?: HealthReport;
}

const API_V1_SUFFIX = '/api/v1';

export function normalizeApiBaseUrl(raw?: string): string {
  const trimmed = (raw ?? '').trim().replace(/\/+$/, '');
  if (trimmed.endsWith(API_V1_SUFFIX)) {
    return trimmed.slice(0, -API_V1_SUFFIX.length).replace(/\/+$/, '');
  }
  return trimmed;
}

const normalizedBaseUrl = normalizeApiBaseUrl(import.meta.env.VITE_API_BASE_URL);
// Resolve empty same-origin baseUrl to window.location.origin so openapi-fetch's
// `new Request(...)` receives an absolute URL in jsdom/Node 24 while preserving
// same-origin `/api` proxy routing in browsers.
const clientBaseUrl =
  normalizedBaseUrl ||
  (typeof window !== 'undefined' && window.location.origin !== 'null'
    ? window.location.origin
    : '');

export const apiClient = createClient<paths>({
  baseUrl: clientBaseUrl,
  // Look up globalThis.fetch at request time so MSW/test interceptors installed
  // after module import are respected.
  fetch: (request) => globalThis.fetch(request),
});

export async function fetchHealth(): Promise<HealthResult> {
  try {
    const { data, error, response } = await apiClient.GET('/api/v1/health');
    if (response.status === 200) {
      return {
        state: data?.status === 'ok' ? 'healthy' : 'degraded',
        report: data,
      };
    }
    if (response.status === 503) {
      return {
        state: 'degraded',
        report: error,
      };
    }
    return { state: 'unreachable' };
  } catch {
    return { state: 'unreachable' };
  }
}
