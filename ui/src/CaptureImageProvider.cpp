#include "CaptureImageProvider.h"

#include <QUrl>

namespace {
void releaseRustImage(void* info) {
    auto* handle = static_cast<CaptureImageHandle*>(info);
    capture_image_handle_release(handle);
}
} // namespace

CaptureImageProvider::CaptureImageProvider(CaptureEngineHandle* engine)
    : QQuickImageProvider(QQuickImageProvider::Image), m_engine(engine) {}

QImage CaptureImageProvider::requestImage(const QString& id, QSize* size, const QSize& requestedSize) {
    if (!m_engine) {
        return {};
    }

    // URL format:
    //   image://capture/frozen/<outputName>?gen=1
    //   image://capture/editor?gen=1
    QString cleanId = id;
    const qsizetype qIdx = cleanId.indexOf(QLatin1Char('?'));
    if (qIdx >= 0) {
        cleanId = cleanId.left(qIdx);
    }

    CaptureFrameView view{};
    int ok = 0;
    if (cleanId == QLatin1String("editor") || cleanId.startsWith(QLatin1String("editor/"))) {
        ok = capture_get_editor_frame(m_engine, &view);
    } else {
        QString outputName;
        if (cleanId.startsWith(QLatin1String("frozen/"))) {
            outputName = QUrl::fromPercentEncoding(cleanId.mid(7).toUtf8());
        } else if (cleanId != QLatin1String("frozen")) {
            outputName = QUrl::fromPercentEncoding(cleanId.toUtf8());
        }
        const QByteArray nameUtf8 = outputName.toUtf8();
        ok = capture_get_frozen_frame(m_engine, nameUtf8.constData(), &view);
    }

    if (!ok || !view.data || view.width == 0 || view.height == 0) {
        return {};
    }

    // Zero-copy QImage backed directly by Rust's Arc<[u8]>
    QImage img(
        view.data,
        static_cast<int>(view.width),
        static_cast<int>(view.height),
        static_cast<qsizetype>(view.stride),
        QImage::Format_RGBA8888,
        &releaseRustImage,
        view.handle
    );

    if (size) {
        *size = img.size();
    }

    if (requestedSize.isValid() && !requestedSize.isEmpty() && requestedSize != img.size()) {
        return img.scaled(requestedSize, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    }
    return img;
}
