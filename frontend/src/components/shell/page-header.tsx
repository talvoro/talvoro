type PageHeaderProps = {
  title: string;
};

export function PageHeader({ title }: PageHeaderProps) {
  return (
    <header className="mb-6">
      <h1 className="font-display text-foreground text-2xl font-semibold tracking-tight">{title}</h1>
    </header>
  );
}
