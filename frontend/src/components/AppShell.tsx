import { useQuery } from '@tanstack/react-query';
import { NavLink, Outlet } from 'react-router-dom';
import { fetchHealth, type HealthResult } from '../api/client';

const NAV_ITEMS = [
  { label: 'Super-Dashboard', path: '/' },
  { label: 'RFQ Dashboard', path: '/rfqs' },
  { label: 'Vendor Dashboard', path: '/vendors' },
  { label: 'Freight-Forwarder', path: '/freight' },
  { label: 'Order & OP', path: '/orders' },
  { label: 'Master Data', path: '/master-data' },
  { label: 'Admin', path: '/admin' },
] as const;

interface BadgeDisplay {
  label: string;
  className: string;
  title?: string;
}

function getBadgeDisplay(
  isPending: boolean,
  data?: HealthResult,
): BadgeDisplay {
  if (isPending) {
    return {
      label: 'Checking API...',
      className: 'status-badge',
    };
  }

  const state = data?.state ?? 'unreachable';
  const report = data?.report;
  const title = report
    ? `Postgres: ${report.postgres}, Redis: ${report.redis}`
    : undefined;

  if (state === 'healthy') {
    return {
      label: 'API Healthy',
      className: 'status-badge status-badge--healthy',
      title,
    };
  }

  if (state === 'degraded') {
    return {
      label: 'API Degraded',
      className: 'status-badge status-badge--degraded',
      title,
    };
  }

  return {
    label: 'API Unreachable',
    className: 'status-badge status-badge--unreachable',
    title,
  };
}

export function AppShell() {
  const { data, isPending } = useQuery({
    queryKey: ['health'],
    queryFn: fetchHealth,
    refetchInterval: 30_000,
  });

  const badge = getBadgeDisplay(isPending, data);

  return (
    <div className="app-shell">
      <aside className="app-sidebar">
        <div className="app-brand">
          <div className="app-brand__name">Atrivona Global</div>
          <div className="app-brand__sub">Admin Platform</div>
        </div>
        <nav className="app-nav" aria-label="Primary">
          {NAV_ITEMS.map((item) => (
            <NavLink
              key={item.path}
              to={item.path}
              end={item.path === '/'}
              className={({ isActive }) =>
                isActive
                  ? 'app-nav__link app-nav__link--active'
                  : 'app-nav__link'
              }
            >
              {item.label}
            </NavLink>
          ))}
        </nav>
      </aside>

      <div className="app-main">
        <header className="app-topbar">
          <span className="app-topbar__label">Operations Console</span>
          <span
            className={badge.className}
            role="status"
            aria-live="polite"
            title={badge.title}
          >
            <span className="status-badge__dot" aria-hidden="true" />
            {badge.label}
          </span>
        </header>
        <main className="app-content">
          <Outlet />
        </main>
      </div>
    </div>
  );
}
