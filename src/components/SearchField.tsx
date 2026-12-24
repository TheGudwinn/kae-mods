import Icon from "./Icons";

/**
 * Search in a row of filters: a magnifier that opens into a field while it is in use.
 * The input is always in the page, so Tab and Ctrl+K reach it; a dot says that a query is still set.
 */
export function SearchField({ value, label, onChange }: { value: string; label: string; onChange: (v: string) => void }) {
  return (
    <label className={`find-box ${value.trim() ? "has-query" : ""}`} title={value.trim() ? `${label}: ${value}` : `${label} (Ctrl+K)`}>
      <Icon name="search" size={18} />
      <input
        data-page-search
        type="search"
        value={value}
        placeholder={label}
        aria-label={label}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          // Escape first clears the query, then closes the field; Enter closes it and keeps the query
          if (e.key === "Enter" || (e.key === "Escape" && !value)) e.currentTarget.blur();
        }}
      />
    </label>
  );
}
