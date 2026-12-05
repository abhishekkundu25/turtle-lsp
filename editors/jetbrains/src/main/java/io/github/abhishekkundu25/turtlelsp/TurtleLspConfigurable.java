package io.github.abhishekkundu25.turtlelsp;

import com.intellij.openapi.fileChooser.FileChooserDescriptorFactory;
import com.intellij.openapi.options.Configurable;
import com.intellij.openapi.project.Project;
import com.intellij.openapi.project.ProjectManager;
import com.intellij.openapi.ui.TextFieldWithBrowseButton;
import com.intellij.util.ui.FormBuilder;
import com.redhat.devtools.lsp4ij.LanguageServerManager;
import javax.swing.JComponent;
import org.jetbrains.annotations.Nls;
import org.jetbrains.annotations.Nullable;

/** Settings | Tools | turtle-lsp: the path of the binary. */
public final class TurtleLspConfigurable implements Configurable {
    private TextFieldWithBrowseButton path;

    @Override
    public @Nls String getDisplayName() {
        return "turtle-lsp";
    }

    @Override
    public @Nullable JComponent createComponent() {
        path = new TextFieldWithBrowseButton();
        path.addBrowseFolderListener(null, FileChooserDescriptorFactory.createSingleFileNoJarsDescriptor()
                .withTitle("turtle-lsp Binary"));
        return FormBuilder.createFormBuilder()
                .addLabeledComponent("Server path:", path)
                .addTooltip("Empty: the server bundled with the plugin, then turtle-lsp on the PATH.")
                .addComponentFillVertically(new javax.swing.JPanel(), 0)
                .getPanel();
    }

    @Override
    public boolean isModified() {
        return !path.getText().trim().equals(TurtleLspSettings.getInstance().getState().serverPath);
    }

    @Override
    public void apply() {
        TurtleLspSettings.getInstance().getState().serverPath = path.getText().trim();
        // The next start runs the new binary.
        for (Project project : ProjectManager.getInstance().getOpenProjects()) {
            LanguageServerManager manager = LanguageServerManager.getInstance(project);
            manager.stop(TurtleLanguageServerFactory.SERVER_ID);
            manager.start(TurtleLanguageServerFactory.SERVER_ID);
        }
    }

    @Override
    public void reset() {
        path.setText(TurtleLspSettings.getInstance().getState().serverPath);
    }

    @Override
    public void disposeUIResources() {
        path = null;
    }
}
