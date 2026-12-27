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
        },
        {
            customSyntax: "sugarss",
            files: ["./src/**/*.sss"],
        },
    ],
    plugins: [
        "@stylistic/stylelint-plugin",
        "stylelint-order",
    ],
    rules: {
        "@stylistic/no-extra-semicolons": null,
        "@stylistic/block-closing-brace-newline-before": null,
        "@stylistic/block-opening-brace-newline-before": null,
        "@stylistic/block-opening-brace-space-before": null,
        "@stylistic/color-hex-case": "upper",
        "@stylistic/declaration-block-trailing-semicolon": null,
        "@stylistic/indentation": null,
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

        "at-rule-no-unknown": null,
        "declaration-property-value-no-unknown": null,
        "media-feature-range-notation": "prefix",
        "selector-class-pattern": null,
        "no-empty-source": null,
    },
};
