import { useQuery } from '@tanstack/react-query';
import { NavLink, Outlet } from 'react-router-dom';
import { fetchHealth, type HealthResult } from '../api/client';
import { NAV_ROUTES } from '../routes';

interface BadgeDisplay {
  label: string;
  className: string;
  ariaLabel: string;
  details?: string;
}

function getBadgeDisplay(
  isPending: boolean,
  data?: HealthResult,
): BadgeDisplay {
  if (isPending) {
    return {
      label: 'Checking API...',
      className: 'status-badge',
      ariaLabel: 'Checking API...',
    };
  }

  const state = data?.state ?? 'unreachable';
  const report = data?.report;
  const details = report
    ? `Postgres: ${report.postgres}, Redis: ${report.redis}`
    : undefined;

  let label = 'API Unreachable';
  let className = 'status-badge status-badge--unreachable';
  if (state === 'healthy') {
    label = 'API Healthy';
    className = 'status-badge status-badge--healthy';
  } else if (state === 'degraded') {
    label = 'API Degraded';
    className = 'status-badge status-badge--degraded';
  }

  return {
    label,
    className,
    ariaLabel: details ? `${label} (${details})` : label,
    details,
  };
}

export function AppShell() {
  const { data, isPending } = useQuery({
    queryKey: ['health'],
    queryFn: ({ signal }) => fetchHealth(signal),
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
          {NAV_ROUTES.map((item) => (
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
            aria-label={badge.ariaLabel}
            title={badge.details}
          >
            <span className="status-badge__dot" aria-hidden="true" />
            <span>{badge.label}</span>
          </span>
        </header>
        <main className="app-content">
          <Outlet />
        </main>
      </div>
    </div>
  );
}
