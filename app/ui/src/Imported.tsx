import { t } from "./i18n";
import { Dialog } from "./parts";
import { set, useStore } from "./store";
import type { Imported } from "./types";

const text = ({ what, count }: Imported) => {
  switch (what) {
    case "part": return t("These parts cannot be read and are not in the project:");
    case "missing_component": return t("The library of this computer does not have these components:");
    case "no_maker_file": return t("There is no file of the maker for these components, so their place and direction can be wrong. Add the files of the makers first, then open the project again:");
    case "lost_joints": return t("Joints or wires to parts that are not in the project were left out.");
    case "loops": return t("These movements close a chain that cannot move with them. They are not in the project:");
    case "stuck": return t("These movements are between parts that are also joined firmly. They are not in the project:");
    case "free": return t("These movements followed another one and are free now:");
    case "one_limit": return t("These movements had one limit only. The other limit is very far away:");
    case "screw_places": return t("The place of {0} screws in parts of makers is estimated. Look at them.", count);
    case "screws_left": return t("{0} screws between two parts of makers have no place in the old file and are not in the project.", count);
    case "own_screws": return t("{0} rivets, screws and nuts are not in the library and are simple parts now.", count);
    case "belts": return t("No fitting pulleys, sprockets or spools were found for the belts, chains or ropes of these movements. The movements still follow each other:");
    case "maxtube": return t("The grooves of these tubes are not drawn:");
    case "windows": return t("The openings that made these parts lighter are not cut:");
    case "lettering": return t("The letters on these parts are not drawn:");
    case "maker": return t("The kind of these parts is not known. They are boxes now:");
    case "infill": return t("These printed parts were calculated with infill. Here they have the mass of solid parts:");
    case "material": return t("The material of these parts is not known here, so their mass is unknown:");
    case "weighed": return t("The weighed mass of these components was not taken over:");
    case "poses": return t("These saved poses have no joint in the project and were left out:");
    case "extras": return t("Additional masses are notes now and are not in the mass of the robot:");
    case "wire_routes": return t("The routes of {0} wires were not taken over.", count);
    case "settings": return t("The settings for the bumper and the motor count were not taken over.");
    default: return what;
  }
};

const MOST = 6;

/** What a project of the older application lost on the way */
export function ImportedDialog() {
  const list = useStore((x) => x.imported);
  const close = () => set({ dialog: null });
  return (
    <Dialog title={t("Project of FRC Tasarım")} onClose={close} actions={<button className="main" onClick={close}>{t("Close")}</button>}>
      <p>{t("The project was opened as a new project. The old file does not change. Save asks for a new place.")}</p>
      {!!list.length && <p><b>{t("Look at these points:")}</b></p>}
      <ul className="small">
        {list.map((x) => (
          <li key={x.what}>
            {text(x)}
            {!!x.names.length && <span className="muted"> {x.names.slice(0, MOST).join(", ")}{x.names.length > MOST && ` ${t("and {0} more", x.names.length - MOST)}`}</span>}
          </li>
        ))}
      </ul>
    </Dialog>
  );
}
