const stylistic = {
    "@stylistic/no-extra-semicolons": null,
    "@stylistic/block-closing-brace-newline-before": null,
    "@stylistic/block-opening-brace-newline-before": null,
    "@stylistic/block-opening-brace-space-before": null,
    "@stylistic/color-hex-case": "upper",
    "@stylistic/declaration-block-trailing-semicolon": null,
    "@stylistic/indentation": 4,
    "@stylistic/max-empty-lines": 2,
    "@stylistic/named-grid-areas-alignment": [
        true,
        {
            alignQuotes: true,
        },
    ],
    "@stylistic/no-empty-first-line": null,
    "@stylistic/no-eol-whitespace": null,
    "@stylistic/no-missing-end-of-source-newline": null,
    "@stylistic/selector-max-empty-lines": 2,
    "@stylistic/string-quotes": "double",
};

// The plugin's plain rules don't read SCSS; it has "@stylistic/scss/" versions of them instead.
// Set those from the same values, and turn the plain ones off for SCSS files.
const scssStylistic = Object.fromEntries(
    Object.entries(stylistic).flatMap(([name, value]) => [
        [name, null],
        [name.replace("@stylistic/", "@stylistic/scss/"), value],
    ]),
);

/** @type {import('stylelint').Config} */
export default {
    extends: [
        "@stylistic/stylelint-config",
        "stylelint-config-standard",
        "stylelint-config-clean-order",
    ],
    overrides: [
        {
            customSyntax: "postcss-scss",
            files: ["./src/**/*.scss"],
            rules: scssStylistic,
        },
    ],
    plugins: [
        "@stylistic/stylelint-plugin",
        "stylelint-order",
    ],
    rules: {
        ...stylistic,

        "at-rule-no-unknown": null,
        "declaration-property-value-no-unknown": null,
        "layer-name-pattern": "^(_|[a-z][a-z0-9]*(-[a-z0-9]+)*)$", // kebab-case, or the deliberate "_"
        "media-feature-range-notation": "prefix",
        "selector-class-pattern": null,
        "no-empty-source": null,
    },
};
