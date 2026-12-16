#include "CaptureController.h"

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QProcess>

namespace {
QString takeRustString(char* ptr) {
    if (!ptr) {
        return {};
    }
    QString out = QString::fromUtf8(ptr);
    capture_string_free(ptr);
    return out;
}
} // namespace

CaptureController::CaptureController(
    CaptureEngineHandle* engine,
    const QString& initialAction,
    const QString& initialTarget,
    QObject* parent
)
    : QObject(parent),
      m_engine(engine),
      m_actionMode(initialAction.isEmpty() ? QStringLiteral("photo") : initialAction),
      m_targetMode(initialTarget.isEmpty() ? QStringLiteral("region") : initialTarget) {
    loadTheme(false);
    setupThemeWatcher();
}

void CaptureController::setActionMode(const QString& mode) {
    if (m_actionMode != mode) {
        m_actionMode = mode;
        emit modeChanged();
    }
}

void CaptureController::setTargetMode(const QString& mode) {
    if (m_targetMode != mode) {
        m_targetMode = mode;
        emit modeChanged();
    }
}

void CaptureController::setHdrEnabled(bool enabled) {
    if (m_hdrEnabled != enabled) {
        m_hdrEnabled = enabled;
        emit modeChanged();
    }
}

void CaptureController::setRecFormat(const QString& fmt) {
    if (m_recFormat != fmt) {
        m_recFormat = fmt;
        emit modeChanged();
    }
}

void CaptureController::setRecDuration(int sec) {
    if (m_recDuration != sec) {
        m_recDuration = sec;
        emit modeChanged();
    }
}

void CaptureController::setRecAudio(bool audio) {
    if (m_recAudio != audio) {
        m_recAudio = audio;
        emit modeChanged();
    }
}

void CaptureController::setStatus(const QString& msg) {
    if (m_statusMessage != msg) {
        m_statusMessage = msg;
        emit statusChanged();
    }
}

void CaptureController::loadTheme(bool reload) {
    if (!m_engine) {
        return;
    }
    const QString raw = reload
        ? takeRustString(capture_reload_theme_json(m_engine))
        : takeRustString(capture_theme_json(m_engine));
    const QJsonDocument doc = QJsonDocument::fromJson(raw.toUtf8());
    if (doc.isObject()) {
        m_theme = doc.object().toVariantMap();
        emit themeChanged();
    }
}

void CaptureController::setupThemeWatcher() {
    const QString xdgState = qEnvironmentVariable("XDG_STATE_HOME");
    const QString stateBase = xdgState.isEmpty() ? (QDir::homePath() + QStringLiteral("/.local/state")) : xdgState;
    const QString colorsPath = stateBase + QStringLiteral("/eamm-shell/colors-state.json");
    if (QFileInfo::exists(colorsPath)) {
        m_themeWatcher.addPath(colorsPath);
    }
    connect(&m_themeWatcher, &QFileSystemWatcher::fileChanged, this, [this, colorsPath]() {
        loadTheme(true);
        if (QFileInfo::exists(colorsPath) && !m_themeWatcher.files().contains(colorsPath)) {
            m_themeWatcher.addPath(colorsPath);
        }
    });
}

bool CaptureController::freezeScreens() {
    if (!m_engine) {
        return false;
    }
    char* errPtr = nullptr;
    const int count = capture_freeze_all(m_engine, &errPtr);
    if (count < 0) {
        setStatus(takeRustString(errPtr));
        return false;
    }

    const QJsonDocument outDoc = QJsonDocument::fromJson(takeRustString(capture_outputs_json(m_engine)).toUtf8());
    const QJsonDocument winDoc = QJsonDocument::fromJson(takeRustString(capture_windows_json(m_engine)).toUtf8());
    m_outputs = outDoc.isArray() ? outDoc.array().toVariantList() : QVariantList{};
    m_windows = winDoc.isArray() ? winDoc.array().toVariantList() : QVariantList{};
    ++m_frameGeneration;
    emit sceneChanged();
    return true;
}

QVariantList CaptureController::windowsForOutput(
    const QString& outputName,
    int outX,
    int outY,
    int outW,
    int outH
) const {
    QVariantList result;
    for (const QVariant& item : m_windows) {
        QVariantMap w = item.toMap();
        const QString winOut = w.value(QStringLiteral("outputName")).toString();
        const int wx = w.value(QStringLiteral("x")).toInt();
        const int wy = w.value(QStringLiteral("y")).toInt();
        const int ww = w.value(QStringLiteral("width")).toInt();
        const int wh = w.value(QStringLiteral("height")).toInt();

        const bool byName = !outputName.isEmpty() && !winOut.isEmpty() && winOut == outputName;
        const bool byOverlap = (wx < outX + outW) && (wx + ww > outX) && (wy < outY + outH) && (wy + wh > outY);
        if (byName || (winOut.isEmpty() && byOverlap)) {
            w.insert(QStringLiteral("localX"), wx - outX);
            w.insert(QStringLiteral("localY"), wy - outY);
            result.append(w);
        }
    }
    return result;
}

bool CaptureController::cropAndCopy(const QString& outputName, int x, int y, int width, int height) {
    if (!m_engine || width <= 0 || height <= 0) {
        return false;
    }
    char* errPtr = nullptr;
    const QByteArray outUtf8 = outputName.toUtf8();
    const int ok = capture_crop_and_copy(
        m_engine,
        outUtf8.constData(),
        static_cast<uint32_t>(std::max(0, x)),
        static_cast<uint32_t>(std::max(0, y)),
        static_cast<uint32_t>(width),
        static_cast<uint32_t>(height),
        &errPtr
    );
    if (!ok) {
        setStatus(takeRustString(errPtr));
        return false;
    }
    setStatus(QStringLiteral("Copiado al portapapeles (%1×%2)").arg(width).arg(height));
    return true;
}

QString CaptureController::cropAndSave(const QString& outputName, int x, int y, int width, int height) {
    if (!m_engine || width <= 0 || height <= 0) {
        return {};
    }
    char* errPtr = nullptr;
    const QByteArray outUtf8 = outputName.toUtf8();
    const QString path = takeRustString(capture_crop_and_save(
        m_engine,
        outUtf8.constData(),
        static_cast<uint32_t>(std::max(0, x)),
        static_cast<uint32_t>(std::max(0, y)),
        static_cast<uint32_t>(width),
        static_cast<uint32_t>(height),
        &errPtr
    ));
    if (path.isEmpty()) {
        setStatus(takeRustString(errPtr));
        return {};
    }
    setStatus(QStringLiteral("Guardado: %1").arg(path));
    return path;
}

void CaptureController::openInVium(const QString& filePath) {
    if (filePath.isEmpty()) {
        return;
    }
    QProcess::startDetached(QStringLiteral("eamm-vium-vium"), {filePath});
}

void CaptureController::refreshEditorState() {
    if (!m_engine) {
        return;
    }
    const QJsonDocument doc = QJsonDocument::fromJson(takeRustString(capture_editor_state_json(m_engine)).toUtf8());
    if (doc.isObject()) {
        m_editorState = doc.object().toVariantMap();
    }
    ++m_editorGeneration;
    emit editorChanged();
}

bool CaptureController::openEditorFromCrop(const QString& outputName, int x, int y, int width, int height) {
    if (!m_engine || width <= 0 || height <= 0) {
        return false;
    }
    char* errPtr = nullptr;
    const QByteArray outUtf8 = outputName.toUtf8();
    const int ok = capture_open_editor_from_crop(
        m_engine,
        outUtf8.constData(),
        static_cast<uint32_t>(std::max(0, x)),
        static_cast<uint32_t>(std::max(0, y)),
        static_cast<uint32_t>(width),
        static_cast<uint32_t>(height),
        &errPtr
    );
    if (!ok) {
        setStatus(takeRustString(errPtr));
        return false;
    }
    refreshEditorState();
    setStatus(QStringLiteral("Editor 1:1 listo (%1×%2)").arg(width).arg(height));
    emit editorRequested();
    return true;
}

bool CaptureController::addAnnotationJson(const QString& json) {
    if (!m_engine) {
        return false;
    }
    char* errPtr = nullptr;
    const QByteArray utf8 = json.toUtf8();
    const int ok = capture_editor_add_annotation(m_engine, utf8.constData(), &errPtr);
    if (!ok) {
        setStatus(takeRustString(errPtr));
        return false;
    }
    refreshEditorState();
    return true;
}

bool CaptureController::editorUndo() {
    if (!m_engine) {
        return false;
    }
    const bool ok = capture_editor_undo(m_engine) != 0;
    if (ok) {
        refreshEditorState();
        setStatus(QStringLiteral("Deshacer"));
    }
    return ok;
}

bool CaptureController::editorRedo() {
    if (!m_engine) {
        return false;
    }
    const bool ok = capture_editor_redo(m_engine) != 0;
    if (ok) {
        refreshEditorState();
        setStatus(QStringLiteral("Rehacer"));
    }
    return ok;
}

bool CaptureController::editorClear() {
    if (!m_engine) {
        return false;
    }
    const bool ok = capture_editor_clear(m_engine) != 0;
    if (ok) {
        refreshEditorState();
        setStatus(QStringLiteral("Anotaciones limpiadas"));
    }
    return ok;
}

bool CaptureController::setPolish(bool enabled, const QString& preset, int padding, int cornerRadius, bool shadow) {
    if (!m_engine) {
        return false;
    }
    QJsonObject obj;
    obj.insert(QStringLiteral("enabled"), enabled);
    obj.insert(QStringLiteral("preset"), preset);
    obj.insert(QStringLiteral("padding"), std::max(0, padding));
    obj.insert(QStringLiteral("cornerRadius"), std::max(0, cornerRadius));
    obj.insert(QStringLiteral("shadow"), shadow);
    const QByteArray utf8 = QJsonDocument(obj).toJson(QJsonDocument::Compact);

    char* errPtr = nullptr;
    const int ok = capture_editor_set_polish(m_engine, utf8.constData(), &errPtr);
    if (!ok) {
        setStatus(takeRustString(errPtr));
        return false;
    }
    refreshEditorState();
    return true;
}

bool CaptureController::editorCopy() {
    if (!m_engine) {
        return false;
    }
    char* errPtr = nullptr;
    const int ok = capture_editor_copy(m_engine, &errPtr);
    if (!ok) {
        setStatus(takeRustString(errPtr));
        return false;
    }
    const int ow = m_editorState.value(QStringLiteral("outputWidth")).toInt();
    const int oh = m_editorState.value(QStringLiteral("outputHeight")).toInt();
    setStatus(QStringLiteral("Copiado 1:1 al portapapeles (%1×%2)").arg(ow).arg(oh));
    return true;
}

QString CaptureController::editorSave(const QString& format) {
    if (!m_engine) {
        return {};
    }
    char* errPtr = nullptr;
    const QByteArray fmtUtf8 = format.toUtf8();
    const QString path = takeRustString(capture_editor_save(m_engine, fmtUtf8.constData(), &errPtr));
    if (path.isEmpty()) {
        setStatus(takeRustString(errPtr));
        return {};
    }
    m_lastSavedPath = path;
    setStatus(QStringLiteral("Guardado: %1").arg(path));
    return path;
}

void CaptureController::quitApp() {
    QCoreApplication::quit();
}

QString CaptureController::cropAndOcr(const QString& outputName, int x, int y, int width, int height) {
    if (!m_engine || width <= 0 || height <= 0) {
        return {};
    }
    char* errPtr = nullptr;
    const QByteArray outUtf8 = outputName.toUtf8();
    const QString text = takeRustString(capture_crop_and_ocr(
        m_engine,
        outUtf8.constData(),
        static_cast<uint32_t>(std::max(0, x)),
        static_cast<uint32_t>(std::max(0, y)),
        static_cast<uint32_t>(width),
        static_cast<uint32_t>(height),
        &errPtr
    ));
    if (errPtr) {
        setStatus(takeRustString(errPtr));
        return {};
    }
    setStatus(text.isEmpty() ? QStringLiteral("OCR: sin texto detectado")
                             : QStringLiteral("OCR copiado (%1 caracteres)").arg(text.size()));
    return text;
}

bool CaptureController::startRecording(const QString& outputName, const QString& geometry) {
    if (!m_engine) {
        return false;
    }
    QJsonObject obj;
    obj.insert(QStringLiteral("outputName"), outputName);
    obj.insert(QStringLiteral("geometry"), geometry);
    obj.insert(QStringLiteral("format"), m_recFormat);
    obj.insert(QStringLiteral("durationSec"), std::max(0, m_recDuration));
    obj.insert(QStringLiteral("audio"), m_recAudio);
    obj.insert(QStringLiteral("hdr"), m_hdrEnabled);
    const QByteArray utf8 = QJsonDocument(obj).toJson(QJsonDocument::Compact);

    char* errPtr = nullptr;
    const int ok = capture_start_recording(m_engine, utf8.constData(), &errPtr);
    if (!ok) {
        setStatus(takeRustString(errPtr));
        return false;
    }
    return true;
}

bool CaptureController::openEditorFromFile(const QString& filePath) {
    if (!m_engine || filePath.isEmpty()) {
        return false;
    }
    char* errPtr = nullptr;
    const QByteArray utf8 = filePath.toUtf8();
    const int ok = capture_open_editor_from_file(m_engine, utf8.constData(), &errPtr);
    if (!ok) {
        setStatus(takeRustString(errPtr));
        return false;
    }
    refreshEditorState();
    setStatus(QStringLiteral("Editando: %1").arg(QFileInfo(filePath).fileName()));
    return true;
}

bool CaptureController::editorRotate90() {
    if (!m_engine) {
        return false;
    }
    char* errPtr = nullptr;
    const int ok = capture_editor_rotate_90(m_engine, &errPtr);
    if (!ok) {
        setStatus(takeRustString(errPtr));
        return false;
    }
    refreshEditorState();
    setStatus(QStringLiteral("Rotado 90°"));
    return true;
}

bool CaptureController::editorFlipH() {
    if (!m_engine) {
        return false;
    }
    char* errPtr = nullptr;
    const int ok = capture_editor_flip_h(m_engine, &errPtr);
    if (!ok) {
        setStatus(takeRustString(errPtr));
        return false;
    }
    refreshEditorState();
    setStatus(QStringLiteral("Volteado horizontal"));
    return true;
}

bool CaptureController::editorCropNorm(double nx, double ny, double nw, double nh) {
    if (!m_engine || nw <= 0.002 || nh <= 0.002) {
        return false;
    }
    char* errPtr = nullptr;
    const int ok = capture_editor_crop_norm(
        m_engine,
        static_cast<float>(nx),
        static_cast<float>(ny),
        static_cast<float>(nw),
        static_cast<float>(nh),
        &errPtr
    );
    if (!ok) {
        setStatus(takeRustString(errPtr));
        return false;
    }
    refreshEditorState();
    setStatus(QStringLiteral("Recortado 1:1 (%1×%2)")
                  .arg(m_editorState.value(QStringLiteral("baseWidth")).toInt())
                  .arg(m_editorState.value(QStringLiteral("baseHeight")).toInt()));
    return true;
}

QString CaptureController::editorSaveOverwrite() {
    if (!m_engine) {
        return {};
    }
    char* errPtr = nullptr;
    const QString path = takeRustString(capture_editor_save_overwrite(m_engine, &errPtr));
    if (path.isEmpty()) {
        setStatus(takeRustString(errPtr));
        return {};
    }
    m_lastSavedPath = path;
    setStatus(QStringLiteral("Sobrescrito atómicamente: %1").arg(QFileInfo(path).fileName()));
    return path;
}

QString CaptureController::editorRunOcr() {
    if (!m_engine) {
        return {};
    }
    char* errPtr = nullptr;
    const QString text = takeRustString(capture_editor_ocr(m_engine, &errPtr));
    if (errPtr) {
        setStatus(takeRustString(errPtr));
        return {};
    }
    setStatus(text.isEmpty() ? QStringLiteral("OCR: sin texto detectado")
                             : QStringLiteral("OCR copiado (%1 caracteres)").arg(text.size()));
    return text;
}
