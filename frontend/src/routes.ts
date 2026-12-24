export interface NavRoute {
  readonly label: string;
  readonly path: string;
}

export const NAV_ROUTES: readonly NavRoute[] = [
  { label: 'Super-Dashboard', path: '/' },
  { label: 'RFQ Dashboard', path: '/rfqs' },
  { label: 'Vendor Dashboard', path: '/vendors' },
  { label: 'Freight-Forwarder', path: '/freight' },
  { label: 'Order & OP', path: '/orders' },
  { label: 'Master Data', path: '/master-data' },
  { label: 'Admin', path: '/admin' },
];
