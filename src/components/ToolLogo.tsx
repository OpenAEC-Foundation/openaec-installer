import type { CatalogTool } from "../data/catalog";
import B2Icon from "./B2Icon";

/** Het app-pictogram van een tool; zonder eigen pictogram het icoon van zijn categorie. */
export default function ToolLogo({ tool, size }: { tool: CatalogTool; size: number }) {
  return (
    <span className="tool-logo" style={{ width: size, height: size }}>
      {tool.logo ? <img src={tool.logo} alt="" width={size} height={size} /> : <B2Icon id={`tools.category-${tool.category}`} size={size > 20 ? 24 : 16} />}
    </span>
  );
}
