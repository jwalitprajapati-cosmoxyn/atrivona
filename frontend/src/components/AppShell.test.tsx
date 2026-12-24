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
  vi,
} from 'vitest';
import {
  fetchHealth,
  isHealthReport,
  normalizeApiBaseUrl,
} from '../api/client';
import { NAV_ROUTES } from '../routes';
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
  vi.restoreAllMocks();
});

afterAll(() => {
  server.close();
});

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
            {NAV_ROUTES.map((item) => (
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

describe('isHealthReport', () => {
  it('accepts only valid HealthReport objects', () => {
    expect(
      isHealthReport({ status: 'ok', postgres: 'up', redis: 'up' }),
    ).toBe(true);
    expect(
      isHealthReport({ status: 'degraded', postgres: 'down', redis: 'up' }),
    ).toBe(true);
    expect(isHealthReport(null)).toBe(false);
    expect(isHealthReport('<html>error</html>')).toBe(false);
    expect(isHealthReport({ status: 'ok' })).toBe(false);
    expect(
      isHealthReport({ status: 'unknown', postgres: 'up', redis: 'up' }),
    ).toBe(false);
  });
});

describe('fetchHealth', () => {
  it('forwards AbortSignal to globalThis.fetch', async () => {
    const controller = new AbortController();
    const fetchSpy = vi
      .spyOn(globalThis, 'fetch')
      .mockResolvedValue(
        new Response(
          JSON.stringify({ status: 'ok', postgres: 'up', redis: 'up' }),
          {
            status: 200,
            headers: { 'Content-Type': 'application/json' },
          },
        ),
      );

    const result = await fetchHealth(controller.signal);
    expect(result.state).toBe('healthy');
    expect(fetchSpy).toHaveBeenCalledTimes(1);
    const requestArg = fetchSpy.mock.calls[0][0] as Request;
    expect(requestArg.signal.aborted).toBe(false);
    controller.abort();
    expect(requestArg.signal.aborted).toBe(true);
  });
});

describe('AppShell', () => {
  it('renders_brand_and_primary_navigation_links', async () => {
    renderShell();

    expect(screen.getByText('Atrivona Global')).toBeInTheDocument();
    for (const item of NAV_ROUTES) {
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

  it('shows_api_unreachable_badge_on_500_and_404', async () => {
    for (const status of [500, 404]) {
      server.use(
        http.get(HEALTH_URL, ({ request }) => {
          seenPathnames.push(new URL(request.url).pathname);
          return HttpResponse.json({ code: 'ERR' }, { status });
        }),
      );

      const { unmount } = renderShell();
      expect(await screen.findByText('API Unreachable')).toBeInTheDocument();
      expect(seenPathnames).toEqual(['/api/v1/health']);
      seenPathnames.length = 0;
      unmount();
    }
  });

  it('shows_api_degraded_badge_on_200_with_degraded_status', async () => {
    server.use(
      http.get(HEALTH_URL, ({ request }) => {
        seenPathnames.push(new URL(request.url).pathname);
        return HttpResponse.json(
          { status: 'degraded', postgres: 'down', redis: 'up' },
          { status: 200 },
        );
      }),
    );

    renderShell();

    expect(await screen.findByText('API Degraded')).toBeInTheDocument();
    expect(seenPathnames).toEqual(['/api/v1/health']);
  });

  it('shows_api_unreachable_badge_on_malformed_200_html_body', async () => {
    server.use(
      http.get(HEALTH_URL, ({ request }) => {
        seenPathnames.push(new URL(request.url).pathname);
        return new HttpResponse('<html><body>proxy fallback</body></html>', {
          status: 200,
          headers: { 'Content-Type': 'text/html' },
        });
      }),
    );

    renderShell();

    expect(await screen.findByText('API Unreachable')).toBeInTheDocument();
    const badge = screen.getByRole('status');
    expect(badge.getAttribute('title') ?? '').not.toContain('undefined');
    expect(badge.getAttribute('aria-label') ?? '').not.toContain('undefined');
  });

  it('shows_api_degraded_badge_on_malformed_503_body_without_undefined_details', async () => {
    server.use(
      http.get(HEALTH_URL, ({ request }) => {
        seenPathnames.push(new URL(request.url).pathname);
        return HttpResponse.json({ message: 'bad gateway' }, { status: 503 });
      }),
    );

    renderShell();

    expect(await screen.findByText('API Degraded')).toBeInTheDocument();
    const badge = screen.getByRole('status');
    expect(badge.getAttribute('title') ?? '').not.toContain('undefined');
    expect(badge.getAttribute('aria-label') ?? '').not.toContain('undefined');
  });

  it('exposes_dependency_details_via_aria_label_on_200_and_503', async () => {
    server.use(
      http.get(HEALTH_URL, ({ request }) => {
        seenPathnames.push(new URL(request.url).pathname);
        return HttpResponse.json(
          { status: 'ok', postgres: 'up', redis: 'up' },
          { status: 200 },
        );
      }),
    );

    const { unmount } = renderShell();
    expect(await screen.findByText('API Healthy')).toBeInTheDocument();
    expect(screen.getByRole('status')).toHaveAttribute(
      'aria-label',
      'API Healthy (Postgres: up, Redis: up)',
    );
    unmount();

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
    expect(screen.getByRole('status')).toHaveAttribute(
      'aria-label',
      'API Degraded (Postgres: down, Redis: up)',
    );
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
