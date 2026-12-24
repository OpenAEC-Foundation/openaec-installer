import { LAUNCHER, type App } from "../data/catalog";
import B2Icon from "./B2Icon";
import icon from "../../src-tauri/icons/icon.svg";

/** Het pictogram van een app; zonder eigen pictogram het icoon van zijn categorie. */
export default function AppLogo({ app, size }: { app: Pick<App, "id"> & Partial<App>; size: number }) {
  const logo = app.id === LAUNCHER.id ? icon : app.logo;
  const picture = logo ? (
    <img src={logo} alt="" width={size} height={size} />
  ) : (
    <B2Icon id={`tools.category-${app.category}`} size={size > 20 ? 24 : 16} />
  );
  return (
    <span className="app-logo" style={{ width: size, height: size }}>
      {picture}
    </span>
  );
}
