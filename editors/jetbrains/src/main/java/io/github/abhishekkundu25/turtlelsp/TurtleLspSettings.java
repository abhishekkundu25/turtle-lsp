package io.github.abhishekkundu25.turtlelsp;

import com.intellij.openapi.application.ApplicationManager;
import com.intellij.openapi.components.PersistentStateComponent;
import com.intellij.openapi.components.Service;
import com.intellij.openapi.components.State;
import com.intellij.openapi.components.Storage;
import org.jetbrains.annotations.NotNull;

/**
 * The plugin's own setting: which turtle-lsp binary to run. The server's
 * settings (the {@code turtle} section) are in Settings | Languages &amp;
 * Frameworks | Language Servers, or in the project's turtle-lsp.json.
 */
@Service(Service.Level.APP)
@State(name = "TurtleLspSettings", storages = @Storage("turtle-lsp.xml"))
public final class TurtleLspSettings implements PersistentStateComponent<TurtleLspSettings.State> {
    public static final class State {
        /** An absolute path to turtle-lsp; empty for the bundled one or the PATH. */
        public String serverPath = "";
    }

    private State state = new State();

    public static TurtleLspSettings getInstance() {
        return ApplicationManager.getApplication().getService(TurtleLspSettings.class);
    }

    @Override
    public @NotNull State getState() {
        return state;
    }

    @Override
    public void loadState(@NotNull State loaded) {
        state = loaded;
    }
}
