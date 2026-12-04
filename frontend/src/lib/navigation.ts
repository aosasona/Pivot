import type { Page } from "../models";

export const pageTitle = (page: Page) =>
  ({
    home: "Overview",
    profiles: "Profiles",
    automatic: "Automatic selection",
    wheels: "Devices",
    bindings: "Profile editor",
    virtual: "Virtual input",
    game: "LMU settings",
    settings: "Settings",
    help: "Help & setup",
  })[page];
