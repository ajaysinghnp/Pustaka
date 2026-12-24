//! Contract implementation on top of a swappable [`PdfBackend`].

use std::collections::HashMap;

use pustaka_contract::{
    DocumentEngine, DocumentHandle, DocumentInfo, DocumentSource, OutlineItem, PageIndex, PageInfo,
    PageLink, PageText, PustakaError, RenderRequest, RenderedPage, SearchMatch, SearchOptions,
};

use crate::backend::{BackendDocumentId, PdfBackend};

/// Portable core engine.
///
/// Owns the mapping from public [`DocumentHandle`]s to backend document ids.
pub struct PustakaEngine<B: PdfBackend> {
    backend: B,
    documents: HashMap<DocumentHandle, BackendDocumentId>,
    next_handle: u64,
}

impl<B: PdfBackend> PustakaEngine<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            documents: HashMap::new(),
            next_handle: 1,
        }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    fn backend_document(&self, handle: DocumentHandle) -> Result<BackendDocumentId, PustakaError> {
        self.documents
            .get(&handle)
            .copied()
            .ok_or(PustakaError::DocumentNotFound(handle))
    }
}

impl<B: PdfBackend> DocumentEngine for PustakaEngine<B> {
    fn open(&mut self, source: &DocumentSource) -> Result<DocumentHandle, PustakaError> {
        let backend_document = self.backend.open(source)?;
        let handle = DocumentHandle(self.next_handle);
        self.next_handle += 1;
        self.documents.insert(handle, backend_document);
        Ok(handle)
    }

    fn close(&mut self, handle: DocumentHandle) -> Result<(), PustakaError> {
        let backend_document = self
            .documents
            .remove(&handle)
            .ok_or(PustakaError::DocumentNotFound(handle))?;
        self.backend.close(backend_document);
        Ok(())
    }

    fn document_info(&self, handle: DocumentHandle) -> Result<DocumentInfo, PustakaError> {
        let document = self.backend_document(handle)?;
        self.backend.document_info(document)
    }

    fn page_info(
        &self,
        handle: DocumentHandle,
        page_index: PageIndex,
    ) -> Result<PageInfo, PustakaError> {
        let document = self.backend_document(handle)?;
        self.backend.page_info(document, page_index)
    }

    fn outline(&self, handle: DocumentHandle) -> Result<Vec<OutlineItem>, PustakaError> {
        let document = self.backend_document(handle)?;
        self.backend.outline(document)
    }

    fn page_links(
        &self,
        handle: DocumentHandle,
        page_index: PageIndex,
    ) -> Result<Vec<PageLink>, PustakaError> {
        let document = self.backend_document(handle)?;
        self.backend.page_links(document, page_index)
    }

    fn search(
        &self,
        handle: DocumentHandle,
        query: &str,
        options: &SearchOptions,
    ) -> Result<Vec<SearchMatch>, PustakaError> {
        let document = self.backend_document(handle)?;
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        self.backend.search(document, query, options)
    }

    fn page_text(
        &self,
        handle: DocumentHandle,
        page_index: PageIndex,
    ) -> Result<PageText, PustakaError> {
        let document = self.backend_document(handle)?;
        self.backend.page_text(document, page_index)
    }

    fn render_page(
        &mut self,
        handle: DocumentHandle,
        request: &RenderRequest,
    ) -> Result<RenderedPage, PustakaError> {
        let document = self.backend_document(handle)?;
        self.backend.render_page(document, request)
    }
}
