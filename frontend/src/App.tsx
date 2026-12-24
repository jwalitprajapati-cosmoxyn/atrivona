import { Route, Routes } from 'react-router-dom';
import { AppShell } from './components/AppShell';
import { PlaceholderPage } from './pages/PlaceholderPage';
import { NAV_ROUTES } from './routes';

export function App() {
  return (
    <Routes>
      <Route element={<AppShell />}>
        {NAV_ROUTES.map((item) => (
          <Route
            key={item.path}
            path={item.path}
            element={<PlaceholderPage title={item.label} />}
          />
        ))}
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
