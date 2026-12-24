import { Route, Routes } from 'react-router-dom';
import { AppShell } from './components/AppShell';
import { PlaceholderPage } from './pages/PlaceholderPage';

export function App() {
  return (
    <Routes>
      <Route element={<AppShell />}>
        <Route path="/" element={<PlaceholderPage title="Super-Dashboard" />} />
        <Route
          path="/rfqs"
          element={<PlaceholderPage title="RFQ Dashboard" />}
        />
        <Route
          path="/vendors"
          element={<PlaceholderPage title="Vendor Dashboard" />}
        />
        <Route
          path="/freight"
          element={<PlaceholderPage title="Freight-Forwarder" />}
        />
        <Route path="/orders" element={<PlaceholderPage title="Order & OP" />} />
        <Route
          path="/master-data"
          element={<PlaceholderPage title="Master Data" />}
        />
        <Route path="/admin" element={<PlaceholderPage title="Admin" />} />
        <Route
          path="*"
          element={
            <PlaceholderPage
              title="Page Not Found"
              description="The requested route does not exist."
            />
          }
        />
      </Route>
    </Routes>
  );
}
