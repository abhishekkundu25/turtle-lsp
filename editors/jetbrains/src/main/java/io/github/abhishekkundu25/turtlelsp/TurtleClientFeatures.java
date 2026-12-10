package io.github.abhishekkundu25.turtlelsp;

import com.google.gson.JsonObject;
import com.intellij.codeInsight.codeVision.CodeVisionEntry;
import com.intellij.codeInsight.codeVision.ui.model.ClickableTextCodeVisionEntry;
import com.redhat.devtools.lsp4ij.client.features.LSPClientFeatures;
import com.redhat.devtools.lsp4ij.client.features.LSPCodeLensFeature;
import java.util.List;
import kotlin.Unit;
import org.eclipse.lsp4j.CodeLens;
import org.eclipse.lsp4j.Command;
import org.eclipse.lsp4j.InitializeParams;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

/**
 * What the plugin adds to LSP4IJ's client: when the IDE can show the Query
 * Results panel, it declares {@code experimental["turtle/queryResults"]}, so
 * the server answers {@code turtle.runQuery} with a result object instead of
 * writing a Markdown document, and the "▶ Run query" lens shows that answer
 * in the panel ({@link QueryResults}).
 */
public final class TurtleClientFeatures extends LSPClientFeatures {
    public TurtleClientFeatures() {
        setCodeLensFeature(new CodeLenses());
    }

    @Override
    public void initializeParams(@NotNull InitializeParams params) {
        super.initializeParams(params);
        // Whatever goes wrong here, the server must still start.
        try {
            if (!QueryResults.available()) return;
        } catch (LinkageError e) {
            return;
        }
        Object experimental = params.getCapabilities().getExperimental();
        JsonObject caps = experimental instanceof JsonObject o ? o : new JsonObject();
        caps.addProperty(QueryResults.CAPABILITY, true);
        params.getCapabilities().setExperimental(caps);
    }

    /** The "▶ Run query" lens runs through the panel; every other lens as LSP4IJ runs it. */
    private static final class CodeLenses extends LSPCodeLensFeature {
        @Override
        public @Nullable CodeVisionEntry createCodeVisionEntry(
                @NotNull CodeLens lens, @NotNull String providerId, @NotNull LSPCodeLensContext context) {
            Command command = lens.getCommand();
            String uri = command == null ? null : runQueryUri(command);
            if (uri == null || !QueryResults.available()) {
                return super.createCodeVisionEntry(lens, providerId, context);
            }
            String text = getText(lens);
            if (text == null) return null;
            var project = context.getPsiFile().getProject();
            return new ClickableTextCodeVisionEntry(
                    text,
                    providerId,
                    (event, editor) -> {
                        QueryResults.getInstance(project).run(uri, null);
                        return Unit.INSTANCE;
                    },
                    null,
                    text,
                    text,
                    List.of());
        }
    }

    /** The query document of a {@code turtle.runQuery} command, or {@code null} for another command. */
    static @Nullable String runQueryUri(@NotNull Command command) {
        if (!QueryResults.RUN_QUERY.equals(command.getCommand())) return null;
        List<Object> args = command.getArguments();
        if (args == null || args.isEmpty()) return null;
        Object first = args.get(0);
        if (first instanceof String s) return s;
        if (first instanceof com.google.gson.JsonPrimitive p && p.isString()) return p.getAsString();
        return null;
    }
}
