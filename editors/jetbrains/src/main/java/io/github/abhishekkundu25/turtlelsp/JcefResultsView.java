package io.github.abhishekkundu25.turtlelsp;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.intellij.ide.ui.LafManagerListener;
import com.intellij.openapi.application.ApplicationManager;
import com.intellij.openapi.editor.colors.EditorColorsListener;
import com.intellij.openapi.editor.colors.EditorColorsManager;
import com.intellij.openapi.editor.colors.EditorColorsScheme;
import com.intellij.openapi.util.Disposer;
import com.intellij.ui.JBColor;
import com.intellij.ui.jcef.JBCefBrowser;
import com.intellij.ui.jcef.JBCefBrowserBase;
import com.intellij.ui.jcef.JBCefJSQuery;
import com.intellij.util.ui.UIUtil;
import java.awt.Color;
import java.awt.Font;
import java.io.IOException;
import java.io.InputStream;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.function.Consumer;
import javax.swing.JComponent;
import javax.swing.UIManager;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

/**
 * The VS Code extension's Query Results page in a JCEF browser. The page is
 * {@code query-results-view.js} and {@code query-results.css} as they are
 * (copied from editors/vscode/src at build time), under a shim of VS Code's
 * webview API and the IDE theme as the {@code --vscode-*} variables the
 * styles read. A small module before the view reads the server's answer with
 * the view's own {@code parseAnswer} and makes the copied and exported text
 * with its {@code tsvOf}, {@code csvOf} and {@code jsonOf}.
 */
final class JcefResultsView implements ResultsView {
    private final JBCefBrowser browser;
    private final JBCefJSQuery query;
    private Consumer<JsonObject> handler = m -> {};

    JcefResultsView() {
        browser = JBCefBrowser.createBuilder().build();
        // Created before the page loads, so the page can call it.
        query = JBCefJSQuery.create((JBCefBrowserBase) browser);
        Disposer.register(this, browser);
        Disposer.register(this, query);
        query.addHandler(request -> {
            JsonObject m = parse(request);
            if (m != null) ApplicationManager.getApplication().invokeLater(() -> handler.accept(m));
            return null;
        });
        var bus = ApplicationManager.getApplication().getMessageBus().connect(this);
        bus.subscribe(LafManagerListener.TOPIC, (LafManagerListener) source -> retheme());
        bus.subscribe(EditorColorsManager.TOPIC, (EditorColorsListener) scheme -> retheme());
        browser.loadHTML(page(query.inject("s"), themeCss(), !JBColor.isBright()));
    }

    @Override
    public @NotNull JComponent component() {
        return browser.getComponent();
    }

    @Override
    public void show(@NotNull JsonObject view) {
        run("window.__turtleShow && window.__turtleShow(" + view + ")");
    }

    @Override
    public void onMessage(@NotNull Consumer<JsonObject> handler) {
        this.handler = handler;
    }

    @Override
    public void dispose() {}

    private void run(String js) {
        browser.getCefBrowser().executeJavaScript(js, browser.getCefBrowser().getURL(), 0);
    }

    private void retheme() {
        JsonObject theme = new JsonObject();
        theme.addProperty("css", themeCss());
        theme.addProperty("dark", !JBColor.isBright());
        run("window.__turtleTheme && window.__turtleTheme(" + theme + ")");
    }

    private static @Nullable JsonObject parse(String request) {
        try {
            JsonElement e = JsonParser.parseString(request);
            return e.isJsonObject() ? e.getAsJsonObject() : null;
        } catch (RuntimeException e) {
            return null;
        }
    }

    /** The page: {@code send} is the script that hands the JSON text {@code s} to the IDE. */
    static String page(String send, String theme, boolean dark) {
        String view = resource("query-results-view.js");
        String css = resource("query-results.css");
        return "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n"
                + "<title>Query Results</title>\n"
                + "<style id=\"theme\">" + theme + "</style>\n"
                + "<style>" + css + "</style>\n"
                + "</head>\n<body class=\"" + (dark ? "vscode-dark" : "vscode-light") + "\">\n"
                + "<div id=\"results\"></div>\n"
                + "<script>\n"
                + "window.__turtleSend = function (s) { " + send + " };\n"
                + SHIM
                + "</script>\n"
                + "<script type=\"module\">\n" + BOOTSTRAP + scriptSafe(view) + "\n</script>\n"
                + "</body>\n</html>\n";
    }

    /** VS Code's webview API as the view uses it: messages go to the module's host, the state stays in the page. */
    private static final String SHIM = """
            let state;
            window.acquireVsCodeApi = () => ({
              postMessage: (m) => window.__turtleHost(m),
              getState: () => state,
              setState: (s) => { state = s },
            });
            window.__turtleTheme = (t) => {
              document.getElementById("theme").textContent = t.css;
              document.body.className = t.dark ? "vscode-dark" : "vscode-light";
            };
            """;

    /**
     * The host half the VS Code extension keeps (src/query-results.ts): the
     * server's answer read with {@code parseAnswer}, the text to copy or
     * export made from the result shown. Before the view in the same module,
     * so its functions are in scope; it runs when the view is drawn.
     */
    private static final String BOOTSTRAP = """
            let current;
            const send = (m) => window.__turtleSend(JSON.stringify(m));
            window.__turtleHost = (m) => {
              if (m && (m.type === "copy" || m.type === "export")) {
                const r = current && current.phase === "done" ? current.result : undefined;
                if (!r) return;
                const a = r.answer;
                const text = m.type === "copy" ? tsvOf(a, m.order) : m.format === "csv" ? csvOf(a, m.order) : jsonOf(a, m.order);
                send(m.type === "copy" ? { type: "copy", text } : { type: "export", format: m.format, text });
              } else {
                send(m);
              }
            };
            window.__turtleShow = (v) => {
              const read = v.result === undefined ? undefined : parseAnswer(v.result);
              const view = { ...v, result: read && read.kind === "result" ? read : undefined };
              if (view.phase === "done" && !view.result) {
                view.phase = "failed";
                view.message = "The server's answer could not be read.";
              }
              current = view;
              window.dispatchEvent(new MessageEvent("message", { data: { type: "show", view } }));
            };
            """;

    /** {@code js} inside a script element: no {@code </script} ends it early. */
    private static String scriptSafe(String js) {
        return js.replace("</script", "<\\/script");
    }

    private static String resource(String name) {
        try (InputStream in = JcefResultsView.class.getResourceAsStream("/query-results/" + name)) {
            if (in == null) throw new IllegalStateException("missing resource query-results/" + name);
            return new String(in.readAllBytes(), StandardCharsets.UTF_8);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    /** The IDE theme as the {@code --vscode-*} variables the page's styles read. */
    static String themeCss() {
        EditorColorsScheme scheme = EditorColorsManager.getInstance().getGlobalScheme();
        Font ui = UIUtil.getLabelFont();
        Color fg = UIUtil.getLabelForeground();
        Color bg = scheme.getDefaultBackground();
        Color border = JBColor.border();
        Color button = color("Button.default.startBackground", "Button.default.focusColor", "Component.focusColor");
        Color buttonFg = color("Button.default.foreground", "Button.foreground");
        Color secondary = color("Button.startBackground", "Button.background", "Panel.background");
        Color secondaryFg = color("Button.foreground", "Label.foreground");
        Map<String, String> vars = new LinkedHashMap<>();
        vars.put("foreground", hex(fg));
        vars.put("editor-background", hex(bg));
        vars.put("descriptionForeground", hex(color("Label.infoForeground", "Label.disabledForeground")));
        vars.put("errorForeground", hex(color("Label.errorForeground", "ValidationTooltip.errorBorderColor")));
        vars.put("button-background", hex(button));
        vars.put("button-hoverBackground", hex(button));
        vars.put("button-foreground", hex(buttonFg));
        vars.put("button-border", hex(border));
        vars.put("button-secondaryBackground", hex(secondary));
        vars.put("button-secondaryHoverBackground", hex(secondary));
        vars.put("button-secondaryForeground", hex(secondaryFg));
        vars.put("dropdown-background", hex(color("ComboBox.background", "TextField.background")));
        vars.put("dropdown-foreground", hex(color("ComboBox.foreground", "Label.foreground")));
        vars.put("dropdown-border", hex(border));
        vars.put("editorWidget-border", hex(border));
        vars.put("panel-border", hex(border));
        vars.put("widget-border", hex(border));
        vars.put("focusBorder", hex(color("Component.focusColor", "Focus.borderColor")));
        vars.put("list-hoverBackground", hex(color("List.hoverBackground", "Table.hoverBackground", "List.selectionInactiveBackground")));
        StringBuilder css = new StringBuilder(":root {\n");
        vars.forEach((k, v) -> {
            if (v != null) css.append("  --vscode-").append(k).append(": ").append(v).append(";\n");
        });
        css.append("  --vscode-font-family: ").append(cssFont(ui.getFamily())).append(", system-ui, sans-serif;\n");
        css.append("  --vscode-font-size: ").append(ui.getSize()).append("px;\n");
        css.append("  --vscode-editor-font-family: ").append(cssFont(scheme.getEditorFontName())).append(", monospace;\n");
        css.append("  --vscode-editor-font-size: ").append(scheme.getEditorFontSize()).append("px;\n");
        return css.append("}\n").toString();
    }

    /** The first of the UI colours {@code keys} the theme has. */
    private static @Nullable Color color(String... keys) {
        for (String k : keys) {
            Color c = UIManager.getColor(k);
            if (c != null) return c;
        }
        return null;
    }

    private static @Nullable String hex(@Nullable Color c) {
        return c == null ? null : String.format("#%02x%02x%02x", c.getRed(), c.getGreen(), c.getBlue());
    }

    private static String cssFont(String family) {
        return "\"" + family.replace("\\", "").replace("\"", "") + "\"";
    }
}
