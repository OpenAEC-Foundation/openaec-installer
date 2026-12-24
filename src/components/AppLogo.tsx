import { LAUNCHER, type App } from "../data/catalog";
import B2Icon from "./B2Icon";
import OpenAecLogo from "./OpenAecLogo";

/** Het pictogram van een app; zonder eigen pictogram het icoon van zijn categorie. */
export default function AppLogo({ app, size }: { app: Pick<App, "id"> & Partial<App>; size: number }) {
  const picture = app.logo ? (
    <img src={app.logo} alt="" width={size} height={size} />
  ) : app.id === LAUNCHER.id ? (
    <OpenAecLogo size={size} />
  ) : (
    <B2Icon id={`tools.category-${app.category}`} size={size > 20 ? 24 : 16} />
  );
  return (
    <span className="app-logo" style={{ width: size, height: size }}>
      {picture}
    </span>
  );
}
