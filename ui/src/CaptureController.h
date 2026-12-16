#pragma once

#include <QFileSystemWatcher>
#include <QObject>
#include <QString>
#include <QVariantList>
#include <QVariantMap>

#include "capture_ffi.h"

class CaptureController : public QObject {
    Q_OBJECT
    Q_PROPERTY(QVariantMap theme READ theme NOTIFY themeChanged)
    Q_PROPERTY(QVariantList outputs READ outputs NOTIFY sceneChanged)
    Q_PROPERTY(QVariantList windows READ windows NOTIFY sceneChanged)
    Q_PROPERTY(QString actionMode READ actionMode WRITE setActionMode NOTIFY modeChanged)
    Q_PROPERTY(QString targetMode READ targetMode WRITE setTargetMode NOTIFY modeChanged)
    Q_PROPERTY(bool hdrEnabled READ hdrEnabled WRITE setHdrEnabled NOTIFY modeChanged)
    Q_PROPERTY(QString recFormat READ recFormat WRITE setRecFormat NOTIFY modeChanged)
    Q_PROPERTY(int recDuration READ recDuration WRITE setRecDuration NOTIFY modeChanged)
    Q_PROPERTY(bool recAudio READ recAudio WRITE setRecAudio NOTIFY modeChanged)
    Q_PROPERTY(QString statusMessage READ statusMessage NOTIFY statusChanged)
    Q_PROPERTY(int frameGeneration READ frameGeneration NOTIFY sceneChanged)
    Q_PROPERTY(int editorGeneration READ editorGeneration NOTIFY editorChanged)
    Q_PROPERTY(QVariantMap editorState READ editorState NOTIFY editorChanged)
    Q_PROPERTY(QString lastSavedPath READ lastSavedPath NOTIFY statusChanged)

public:
    explicit CaptureController(
        CaptureEngineHandle* engine,
        const QString& initialAction,
        const QString& initialTarget,
        QObject* parent = nullptr
    );

    QVariantMap theme() const { return m_theme; }
    QVariantList outputs() const { return m_outputs; }
    QVariantList windows() const { return m_windows; }
    QString actionMode() const { return m_actionMode; }
    QString targetMode() const { return m_targetMode; }
    bool hdrEnabled() const { return m_hdrEnabled; }
    QString recFormat() const { return m_recFormat; }
    int recDuration() const { return m_recDuration; }
    bool recAudio() const { return m_recAudio; }
    QString statusMessage() const { return m_statusMessage; }
    int frameGeneration() const { return m_frameGeneration; }
    int editorGeneration() const { return m_editorGeneration; }
    QVariantMap editorState() const { return m_editorState; }
    QString lastSavedPath() const { return m_lastSavedPath; }

    void setActionMode(const QString& mode);
    void setTargetMode(const QString& mode);
    void setHdrEnabled(bool enabled);
    void setRecFormat(const QString& fmt);
    void setRecDuration(int sec);
    void setRecAudio(bool audio);

    Q_INVOKABLE bool freezeScreens();
    Q_INVOKABLE QVariantList windowsForOutput(const QString& outputName, int outX, int outY, int outW, int outH) const;
    Q_INVOKABLE bool cropAndCopy(const QString& outputName, int x, int y, int width, int height);
    Q_INVOKABLE QString cropAndSave(const QString& outputName, int x, int y, int width, int height);
    Q_INVOKABLE QString cropAndOcr(const QString& outputName, int x, int y, int width, int height);
    Q_INVOKABLE bool startRecording(const QString& outputName, const QString& geometry);
    Q_INVOKABLE bool openEditorFromCrop(const QString& outputName, int x, int y, int width, int height);
    Q_INVOKABLE bool openEditorFromFile(const QString& filePath);
    Q_INVOKABLE bool addAnnotationJson(const QString& json);
    Q_INVOKABLE bool editorUndo();
    Q_INVOKABLE bool editorRedo();
    Q_INVOKABLE bool editorClear();
    Q_INVOKABLE bool editorRotate90();
    Q_INVOKABLE bool editorFlipH();
    Q_INVOKABLE bool editorCropNorm(double nx, double ny, double nw, double nh);
    Q_INVOKABLE QString editorSaveOverwrite();
    Q_INVOKABLE QString editorRunOcr();
    Q_INVOKABLE bool setPolish(bool enabled, const QString& preset, int padding, int cornerRadius, bool shadow);
    Q_INVOKABLE bool editorCopy();
    Q_INVOKABLE QString editorSave(const QString& format);
    Q_INVOKABLE void openInVium(const QString& filePath);
    Q_INVOKABLE void quitApp();

signals:
    void themeChanged();
    void sceneChanged();
    void modeChanged();
    void statusChanged();
    void editorChanged();
    void editorRequested();

private:
    void loadTheme(bool reload);
    void setupThemeWatcher();
    void setStatus(const QString& msg);
    void refreshEditorState();

    CaptureEngineHandle* m_engine = nullptr;
    QFileSystemWatcher m_themeWatcher;
    QVariantMap m_theme;
    QVariantList m_outputs;
    QVariantList m_windows;
    QString m_actionMode;
    QString m_targetMode;
    bool m_hdrEnabled = false;
    QString m_recFormat = QStringLiteral("mp4");
    int m_recDuration = 0;
    bool m_recAudio = false;
    QString m_statusMessage;
    QString m_lastSavedPath;
    int m_frameGeneration = 0;
    int m_editorGeneration = 0;
    QVariantMap m_editorState;
};
