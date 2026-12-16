package io.github.abhishekkundu25.turtlelsp;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonPrimitive;
import com.intellij.icons.AllIcons;
import com.google.gson.JsonObject;
import com.intellij.openapi.Disposable;
import com.intellij.openapi.application.ApplicationManager;
import com.intellij.openapi.components.Service;
import com.intellij.openapi.diagnostic.Logger;
import com.intellij.openapi.fileChooser.FileChooserFactory;
import com.intellij.openapi.fileChooser.FileSaverDescriptor;
import com.intellij.openapi.ide.CopyPasteManager;
import com.intellij.openapi.project.Project;
import com.intellij.openapi.ui.Messages;
import com.intellij.openapi.util.Disposer;
import com.intellij.openapi.vfs.VirtualFile;
import com.intellij.openapi.vfs.VirtualFileWrapper;
import com.intellij.openapi.wm.StatusBar;
import com.intellij.openapi.wm.ToolWindow;
import com.intellij.openapi.wm.ToolWindowAnchor;
import com.intellij.openapi.wm.ToolWindowManager;
import com.intellij.ui.content.Content;
import com.intellij.ui.content.ContentFactory;
import com.intellij.ui.jcef.JBCefApp;
import com.intellij.util.concurrency.AppExecutorUtil;
import com.redhat.devtools.lsp4ij.LSPIJUtils;
import com.redhat.devtools.lsp4ij.LanguageServerManager;
import java.awt.datatransfer.StringSelection;
import kotlin.Unit;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionException;
import java.util.function.Function;
import java.util.function.Supplier;
import org.eclipse.lsp4j.ExecuteCommandParams;
import org.eclipse.lsp4j.jsonrpc.ResponseErrorException;
import org.eclipse.lsp4j.jsonrpc.messages.ResponseErrorCode;
import org.eclipse.lsp4j.services.LanguageServer;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

/**
 * The Query Results tool window: a tab per query document, each showing the
 * answer of its last "▶ Run query" in the VS Code extension's page
 * ({@link ResultsView}). The server answers {@code turtle.runQuery} with a
 * result object because the client declared {@link #CAPABILITY}
 * (docs/specs/query-results-panel.md, "Server seam"). Each run gets a number;
 * only the latest one's answer is shown. The page asks for reruns (with the
 * chosen reasoning) and hands over the text to copy or export.
 *
 * <p>Everything here runs on the EDT, but the request to the server, the
 * reading of its answer and the writing of an export.
 */
@Service(Service.Level.PROJECT)
public final class QueryResults implements Disposable {
    static final String RUN_QUERY = "turtle.runQuery";
    static final String CAPABILITY = "turtle/queryResults";
    static final String TOOL_WINDOW = "Query Results";

    /**
     * Makes a tab's page, or {@code null} when the IDE cannot show one (no
     * JCEF): then the capability is not declared and the server writes the
     * Markdown document as for any client. The tests set a recording one.
     */
    static volatile @Nullable Supplier<ResultsView> views = jcef();

    /** JCEF's pages, when the IDE has JCEF and this plugin sees it (from 2026.x it is a plugin of its own). */
    private static @Nullable Supplier<ResultsView> jcef() {
        try {
            return JBCefApp.isSupported() ? JcefResultsView::new : null;
        } catch (LinkageError e) {
            Logger.getInstance(QueryResults.class).info("No JCEF: Run query results open as Markdown", e);
            return null;
        }
    }

    /** Looks the running server up ({@code null} when it is not running). The tests hold the lookup. */
    static volatile Function<Project, CompletableFuture<@Nullable LanguageServer>> servers = project ->
            LanguageServerManager.getInstance(project).getLanguageServer(TurtleLanguageServerFactory.SERVER_ID)
                    .thenApply(ls -> ls == null ? null : ls.getServer());

    /** The panel can be shown: the client declares {@link #CAPABILITY}. */
    static boolean available() {
        return views != null;
    }

    public static QueryResults getInstance(@NotNull Project project) {
        return project.getService(QueryResults.class);
    }

    private final Project project;
    /** The open tabs, by query document ({@link #key}). */
    private final Map<String, Panel> panels = new LinkedHashMap<>();

    public QueryResults(@NotNull Project project) {
        this.project = project;
    }

    /**
     * Runs the query of the document {@code uri} and shows the answer in its
     * tab, with {@code reasoning} ({@code off}, {@code default},
     * {@code complete}) or, when {@code null}, the {@code query.reasoning}
     * setting.
     */
    public void run(@NotNull String uri, @Nullable String reasoning) {
        ApplicationManager.getApplication().assertIsDispatchThread();
        Panel existing = panels.get(key(uri));
        Panel panel = existing != null ? existing : open(uri);
        if (panel == null) return;
        int run = panel.start(reasoning);
        List<Object> args = new ArrayList<>();
        args.add(uri);
        if (reasoning != null) {
            JsonObject options = new JsonObject();
            options.addProperty("reasoning", reasoning);
            args.add(options);
        }
        ExecuteCommandParams params = new ExecuteCommandParams(RUN_QUERY, args);
        // Back on the EDT, "still wanted" (the tab open, no newer run), the send
        // and the record of the request are one step: dispose cannot come between.
        servers.apply(project).whenComplete((ls, err) -> later(() -> {
            if (panel.disposed || run != panel.runs) return;
            if (err != null || ls == null) {
                panel.fail(run, err != null ? err : new IllegalStateException("turtle-lsp is not running."));
                return;
            }
            CompletableFuture<Object> request = ls.getWorkspaceService().executeCommand(params);
            panel.pending = request;
            // Read and written as text once, off the EDT: a result can be large.
            request.thenApplyAsync(Answer::read, AppExecutorUtil.getAppExecutorService()).whenComplete((answer, failure) -> later(() -> {
                // The raw answer is not kept once read.
                if (panel.pending == request) panel.pending = null;
                if (panel.disposed) return;
                if (failure != null) panel.fail(run, failure);
                else panel.finish(run, answer);
            }));
        }));
    }

    private void later(Runnable r) {
        ApplicationManager.getApplication().invokeLater(r, project.getDisposed());
    }

    /** The server's answer, read: whether the run was cancelled, and a result's name and JSON text. */
    private record Answer(boolean cancelled, @Nullable String name, @Nullable String result) {
        static Answer read(@Nullable Object raw) {
            if (!(json(raw) instanceof JsonObject o)) return new Answer(false, null, null);
            return new Answer(isTrue(o.get("cancelled")), string(o, "name"), o.has("answer") ? o.toString() : null);
        }
    }

    /** Asks where an export goes: {@code null} when the user cancels. The tests answer it. */
    interface Saver {
        @Nullable VirtualFileWrapper save(@NotNull Project project, @Nullable VirtualFile dir, @NotNull String name, @NotNull String format);
    }

    static volatile Saver saver = (project, dir, name, format) -> FileChooserFactory.getInstance()
            .createSaveFileDialog(new FileSaverDescriptor("Export Query Results", "", format), project)
            .save(dir, name);

    /** One spelling of a document's URI: its file's, when the IDE has it. */
    private static String key(String uri) {
        VirtualFile file = LSPIJUtils.findResourceFor(uri);
        return file != null ? file.getUrl() : uri;
    }

    private static String nameOf(String uri) {
        VirtualFile file = LSPIJUtils.findResourceFor(uri);
        return file != null ? file.getName() : uri.substring(uri.lastIndexOf('/') + 1);
    }

    private @Nullable Panel open(String uri) {
        Supplier<ResultsView> make = views;
        if (make == null) return null;
        ToolWindow window = toolWindow();
        ResultsView view = make.get();
        Content content = ContentFactory.getInstance().createContent(view.component(), nameOf(uri), false);
        content.setCloseable(true);
        Panel panel = new Panel(uri, view, content);
        content.setDisposer(panel);
        panels.put(key(uri), panel);
        window.getContentManager().addContent(content);
        window.getContentManager().setSelectedContent(content, false);
        window.show();
        return panel;
    }

    /** The tool window, registered when the first query runs. */
    private ToolWindow toolWindow() {
        ToolWindowManager manager = ToolWindowManager.getInstance(project);
        ToolWindow window = manager.getToolWindow(TOOL_WINDOW);
        if (window != null) return window;
        return manager.registerToolWindow(TOOL_WINDOW, b -> {
            b.icon = AllIcons.Toolwindows.ToolWindowFind;
            b.anchor = ToolWindowAnchor.BOTTOM;
            b.canCloseContent = true;
            return Unit.INSTANCE;
        });
    }

    @Override
    public void dispose() {
        for (Panel p : List.copyOf(panels.values())) Disposer.dispose(p);
    }

    /** One query document's tab. */
    private final class Panel implements Disposable {
        final String uri;
        final ResultsView view;
        final Content content;
        /** The last result shown, as the server answered it (JSON text), and its name. */
        @Nullable String result;
        @Nullable String resultName;
        /** What the page shows, {@code {phase, reasoning?, message?, result?}} as text, and its phase. */
        String shown = view("running", null);
        String shownPhase = "running";
        /** The reasoning of the last run started: the Inferred choice until its result comes back. */
        @Nullable String reasoning;
        int runs;
        @Nullable CompletableFuture<Object> pending;
        boolean disposed;

        Panel(String uri, ResultsView view, Content content) {
            this.uri = uri;
            this.view = view;
            this.content = content;
            Disposer.register(this, view);
            view.onMessage(this::receive);
        }

        /** A run starts: "Running…" over the last result, the run before cancelled. Returns the run's number. */
        int start(@Nullable String reasoning) {
            if (pending != null) pending.cancel(true);
            this.reasoning = reasoning;
            show("running", null);
            if (runs > 0) reveal();
            return ++runs;
        }

        void finish(int run, Answer answer) {
            if (run != runs) return;
            if (answer.cancelled()) {
                show("cancelled", null);
                return;
            }
            // The run number already rejects older runs' answers; the server writes
            // the URI in its own spelling, so it is not compared.
            if (answer.result() != null) {
                result = answer.result();
                resultName = answer.name();
                if (resultName != null) content.setDisplayName(resultName);
                show("done", null);
                return;
            }
            // Not a result: a server without the result object answers its summary
            // and opens the Markdown document, so a new tab closes; an older one
            // goes back to its last result.
            if (result != null) show("done", null);
            else toolWindow().getContentManager().removeContent(content, true);
        }

        void fail(int run, Throwable err) {
            if (run != runs) return;
            Throwable cause = err instanceof CompletionException && err.getCause() != null ? err.getCause() : err;
            if (cause instanceof ResponseErrorException e
                    && e.getResponseError().getCode() == ResponseErrorCode.RequestCancelled.getValue()) {
                show("cancelled", null);
                return;
            }
            if (cause instanceof java.util.concurrent.CancellationException) {
                show("cancelled", null);
                return;
            }
            show("failed", Objects.requireNonNullElse(cause.getMessage(), cause.toString()));
        }

        /**
         * A view of {@code phase} over the last result, with the run's reasoning
         * until a result is done. The result's text is put in as it is: the EDT
         * does not read or write it again.
         */
        private String view(String phase, @Nullable String message) {
            JsonObject v = new JsonObject();
            v.addProperty("phase", phase);
            if (reasoning != null && !"done".equals(phase)) v.addProperty("reasoning", reasoning);
            if (message != null) v.addProperty("message", message);
            String head = v.toString();
            return result == null ? head : head.substring(0, head.length() - 1) + ",\"result\":" + result + "}";
        }

        private void show(String phase, @Nullable String message) {
            shown = view(phase, message);
            shownPhase = phase;
            if (!disposed) view.show(shown);
        }

        private void reveal() {
            ToolWindow window = toolWindow();
            window.getContentManager().setSelectedContent(content, false);
            window.show();
        }

        private void receive(JsonObject m) {
            if (disposed) return;
            String type = string(m, "type");
            if (type == null) return;
            switch (type) {
                case "ready" -> view.show(shown);
                case "rerun" -> {
                    String r = string(m, "reasoning");
                    if (r != null && List.of("off", "default", "complete").contains(r)) run(uri, r);
                }
                case "copy" -> {
                    String text = string(m, "text");
                    if (text == null || !"done".equals(shownPhase)) return;
                    CopyPasteManager.getInstance().setContents(new StringSelection(text));
                    StatusBar.Info.set("Query results copied", project);
                }
                case "export" -> exportAs(string(m, "format"), string(m, "text"));
                default -> {}
            }
        }

        private void exportAs(@Nullable String format, @Nullable String text) {
            if (text == null || !("csv".equals(format) || "json".equals(format))) return;
            if (!"done".equals(shownPhase) || result == null) return;
            String stem = Objects.requireNonNullElse(resultName, "results").replaceFirst("\\.[^.]*$", "");
            VirtualFile query = LSPIJUtils.findResourceFor(uri);
            VirtualFile dir = query == null ? null : query.getParent();
            VirtualFileWrapper target = saver.save(project, dir, stem + "." + format, format);
            if (target == null) return;
            // Written off the EDT: a large result takes a while.
            ApplicationManager.getApplication().executeOnPooledThread(() -> {
                try {
                    Files.writeString(target.getFile().toPath(), text, StandardCharsets.UTF_8);
                    target.getVirtualFile(true);
                    later(() -> StatusBar.Info.set("Query results exported to " + target.getFile().getName(), project));
                } catch (IOException e) {
                    later(() -> Messages.showErrorDialog(
                            project, "The query results were not exported: " + e.getMessage(), TOOL_WINDOW));
                }
            });
        }

        @Override
        public void dispose() {
            disposed = true;
            panels.remove(key(uri), this);
            if (pending != null) pending.cancel(true);
        }
    }

    /**
     * The server's answer as JSON. LSP4IJ reads a result it has no type for
     * with Gson's default: maps, lists and every number a {@code Double}.
     */
    static JsonElement json(@Nullable Object v) {
        if (v == null) return JsonNull.INSTANCE;
        if (v instanceof JsonElement e) return e;
        if (v instanceof Map<?, ?> m) {
            JsonObject o = new JsonObject();
            m.forEach((k, x) -> o.add(String.valueOf(k), json(x)));
            return o;
        }
        if (v instanceof Iterable<?> list) {
            JsonArray a = new JsonArray();
            list.forEach(x -> a.add(json(x)));
            return a;
        }
        if (v instanceof Double d && d == Math.rint(d) && !d.isInfinite() && Math.abs(d) < 0x1p53) {
            return new JsonPrimitive(d.longValue());
        }
        if (v instanceof Number n) return new JsonPrimitive(n);
        if (v instanceof Boolean b) return new JsonPrimitive(b);
        return new JsonPrimitive(v.toString());
    }

    private static boolean isTrue(@Nullable JsonElement e) {
        return e != null && e.isJsonPrimitive() && e.getAsJsonPrimitive().isBoolean() && e.getAsBoolean();
    }

    private static @Nullable String string(@NotNull JsonObject o, @NotNull String member) {
        JsonElement e = o.get(member);
        return e != null && e.isJsonPrimitive() && e.getAsJsonPrimitive().isString() ? e.getAsString() : null;
    }
}
