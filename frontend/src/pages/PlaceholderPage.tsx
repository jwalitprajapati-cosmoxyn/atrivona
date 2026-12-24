interface PlaceholderPageProps {
  title: string;
  description?: string;
}

export function PlaceholderPage({ title, description }: PlaceholderPageProps) {
  return (
    <section className="placeholder-page">
      <h1 className="placeholder-page__title">{title}</h1>
      <div className="placeholder-page__card">
        {description ??
          'Phase 0 walking skeleton route. Domain workflows will be delivered in subsequent phases.'}
      </div>
    </section>
  );
}
