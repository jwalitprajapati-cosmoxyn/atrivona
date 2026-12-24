import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { http, HttpResponse } from 'msw';
import { setupServer } from 'msw/node';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import {
  afterAll,
  afterEach,
  beforeAll,
  describe,
  expect,
  it,
} from 'vitest';
import { normalizeApiBaseUrl } from '../api/client';
import { AppShell } from './AppShell';

const seenPathnames: string[] = [];

const HEALTH_URL = `${window.location.origin}/api/v1/health`;

const server = setupServer(
  http.get(HEALTH_URL, ({ request }) => {
    seenPathnames.push(new URL(request.url).pathname);
    return HttpResponse.json(
      { status: 'ok', postgres: 'up', redis: 'up' },
      { status: 200 },
    );
  }),
);

beforeAll(() => {
  server.listen({ onUnhandledFrame: 'error' });
});

afterEach(() => {
  server.resetHandlers();
  seenPathnames.length = 0;
});

afterAll(() => {
  server.close();
});

const EXPECTED_NAV = [
  { label: 'Super-Dashboard', path: '/' },
  { label: 'RFQ Dashboard', path: '/rfqs' },
  { label: 'Vendor Dashboard', path: '/vendors' },
  { label: 'Freight-Forwarder', path: '/freight' },
  { label: 'Order & OP', path: '/orders' },
  { label: 'Master Data', path: '/master-data' },
  { label: 'Admin', path: '/admin' },
] as const;

function renderShell(initialEntry = '/') {
  const queryClient = new QueryClient({
    defaultOptions: {
      queries: {
        retry: false,
      },
    },
  });

  return render(
    <QueryClientProvider client={queryClient}>
      <MemoryRouter initialEntries={[initialEntry]}>
        <Routes>
          <Route element={<AppShell />}>
            {EXPECTED_NAV.map((item) => (
              <Route
                key={item.path}
                path={item.path}
                element={<h1>{item.label}</h1>}
              />
            ))}
          </Route>
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe('normalizeApiBaseUrl', () => {
  it('returns empty string for undefined, empty, whitespace, or /api/v1 values', () => {
    expect(normalizeApiBaseUrl(undefined)).toBe('');
    expect(normalizeApiBaseUrl('')).toBe('');
    expect(normalizeApiBaseUrl('   ')).toBe('');
    expect(normalizeApiBaseUrl('/api/v1')).toBe('');
    expect(normalizeApiBaseUrl('  /api/v1/  ')).toBe('');
    expect(normalizeApiBaseUrl('http://127.0.0.1:8080/')).toBe(
      'http://127.0.0.1:8080',
    );
    expect(normalizeApiBaseUrl('http://127.0.0.1:8080/api/v1/')).toBe(
      'http://127.0.0.1:8080',
    );
  });
});

describe('AppShell', () => {
  it('renders_brand_and_primary_navigation_links', async () => {
    renderShell();

    expect(screen.getByText('Atrivona Global')).toBeInTheDocument();
    for (const item of EXPECTED_NAV) {
      const link = screen.getByRole('link', { name: item.label });
      expect(link).toHaveAttribute('href', item.path);
    }

    await screen.findByText('API Healthy');
    expect(seenPathnames).toEqual(['/api/v1/health']);
  });

  it('shows_api_healthy_badge_on_200', async () => {
    server.use(
      http.get(HEALTH_URL, ({ request }) => {
        seenPathnames.push(new URL(request.url).pathname);
        return HttpResponse.json(
          { status: 'ok', postgres: 'up', redis: 'up' },
          { status: 200 },
        );
      }),
    );

    renderShell();

    expect(await screen.findByText('API Healthy')).toBeInTheDocument();
    expect(seenPathnames).toEqual(['/api/v1/health']);
  });

  it('shows_api_degraded_badge_on_503', async () => {
    server.use(
      http.get(HEALTH_URL, ({ request }) => {
        seenPathnames.push(new URL(request.url).pathname);
        return HttpResponse.json(
          { status: 'degraded', postgres: 'down', redis: 'up' },
          { status: 503 },
        );
      }),
    );

    renderShell();

    expect(await screen.findByText('API Degraded')).toBeInTheDocument();
    expect(seenPathnames).toEqual(['/api/v1/health']);
  });

  it('shows_api_unreachable_badge_on_network_error', async () => {
    server.use(
      http.get(HEALTH_URL, ({ request }) => {
        seenPathnames.push(new URL(request.url).pathname);
        return HttpResponse.error();
      }),
    );

    renderShell();

    expect(await screen.findByText('API Unreachable')).toBeInTheDocument();
    expect(seenPathnames).toEqual(['/api/v1/health']);
  });

  it('switches_page_heading_on_nav_click', async () => {
    const user = userEvent.setup();
    renderShell();

    expect(
      screen.getByRole('heading', { name: 'Super-Dashboard' }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole('link', { name: 'RFQ Dashboard' }));

    expect(
      await screen.findByRole('heading', { name: 'RFQ Dashboard' }),
    ).toBeInTheDocument();
    await screen.findByText('API Healthy');
    expect(seenPathnames).toEqual(['/api/v1/health']);
  });
});
