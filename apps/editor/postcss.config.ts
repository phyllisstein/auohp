// plugins:
//   postcss-mixins: {}
//   postcss-functions: {}
//   postcss-simple-vars: {}
//   postcss-nested: {}
//   postcss-import: {}
//   postcss-import-ext-glob: {}
//

import { type Config } from "postcss-load-config";
import * as functions from "./src/styles/functions";

const config: Config = {
    plugins: {
        "postcss-mixins": {},
        "postcss-functions": { functions },
        "postcss-simple-vars": {},
        "postcss-nested": {},
        "postcss-import-ext-glob": {},
        "postcss-import": {},
    },
};

export default config;
