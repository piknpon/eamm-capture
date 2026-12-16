#pragma once

#include <QImage>
#include <QQuickImageProvider>
#include <QString>

#include "capture_ffi.h"

class CaptureImageProvider : public QQuickImageProvider {
public:
    explicit CaptureImageProvider(CaptureEngineHandle* engine);

    QImage requestImage(const QString& id, QSize* size, const QSize& requestedSize) override;

private:
    CaptureEngineHandle* m_engine = nullptr;
};
