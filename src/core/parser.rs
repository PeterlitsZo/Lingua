use super::{
    Error, ErrorKind,
    ast::{Ast, AstNode, MatchArm, MatchPattern},
    lexer::{Lexer, Token, TokenKind},
};

pub(crate) struct Parser<'a> {
    source: &'a str,
    position: usize,
}

impl<'a> Parser<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        Self {
            source,
            position: 0,
        }
    }

    pub(super) fn parse(mut self) -> Result<Ast, Error> {
        let mut nodes = Vec::new();
        while let Some(relative) = self.source[self.position..].find("\\(") {
            let start = self.position + relative;
            if start > self.position {
                nodes.push(AstNode::StringLiteral(
                    self.source[self.position..start].into(),
                ));
            }
            self.position = start + 2;
            nodes.push(self.parse_expression(start)?);
        }
        if self.position < self.source.len() {
            nodes.push(AstNode::StringLiteral(self.source[self.position..].into()));
        }
        let root = match nodes.len() {
            0 => AstNode::StringLiteral(String::new()),
            1 => nodes.pop().expect("one node is present"),
            _ => AstNode::Concat(nodes),
        };
        Ok(Ast { root })
    }

    fn parse_expression(&mut self, start: usize) -> Result<AstNode, Error> {
        let mut lexer = Lexer::new(self.source, self.position);
        let token = lexer.next_token()?;
        if matches!(token.kind, TokenKind::EndOfInput) {
            return Err(Self::error("Unterminated interpolation", start));
        }
        let node = Self::parse_expression_node(&mut lexer, token)?;
        let token = lexer.next_token()?;
        match token.kind {
            TokenKind::CloseParen => {
                self.position = lexer.position();
                Ok(node)
            }
            TokenKind::EndOfInput => Err(Self::error("Unterminated interpolation", start)),
            _ => Err(Self::error("Expected closing parenthesis", token.offset)),
        }
    }

    fn parse_expression_node(lexer: &mut Lexer<'_>, token: Token) -> Result<AstNode, Error> {
        match token.kind {
            TokenKind::Match => Self::parse_match(lexer, token.offset),
            TokenKind::Identifier(ref name)
                if name == "include"
                    && matches!(lexer.peek_token()?.kind, TokenKind::OpenParen) =>
            {
                lexer.next_token()?;
                let argument = lexer.next_token()?;
                if matches!(argument.kind, TokenKind::CloseParen | TokenKind::EndOfInput) {
                    return Err(Self::error(
                        "include expects one path argument",
                        argument.offset,
                    ));
                }
                let path = Self::parse_expression_node(lexer, argument)?;
                let close = lexer.next_token()?;
                if !matches!(close.kind, TokenKind::CloseParen) {
                    return Err(Self::error(
                        "Expected closing parenthesis after include path",
                        close.offset,
                    ));
                }
                Ok(AstNode::Include(Box::new(path)))
            }
            TokenKind::Identifier(ref name)
                if name == "render" && matches!(lexer.peek_token()?.kind, TokenKind::OpenParen) =>
            {
                Self::parse_render(lexer)
            }
            TokenKind::OpenParen => {
                let inner = lexer.next_token()?;
                let node = Self::parse_expression_node(lexer, inner)?;
                let close = lexer.next_token()?;
                if !matches!(close.kind, TokenKind::CloseParen) {
                    return Err(Self::error("Expected closing parenthesis", close.offset));
                }
                Ok(node)
            }
            _ => Self::parse_node(token),
        }
    }

    fn parse_render(lexer: &mut Lexer<'_>) -> Result<AstNode, Error> {
        lexer.next_token()?;
        let token = lexer.next_token()?;
        let path = Box::new(Self::parse_expression_node(lexer, token)?);
        let mut bindings = Vec::new();
        loop {
            let separator = lexer.next_token()?;
            match separator.kind {
                TokenKind::CloseParen => break,
                TokenKind::Comma => {}
                _ => {
                    return Err(Self::error(
                        "Expected comma or closing parenthesis after render argument",
                        separator.offset,
                    ));
                }
            }
            let token = lexer.next_token()?;
            if matches!(token.kind, TokenKind::CloseParen) {
                break;
            }
            let TokenKind::Identifier(name) = token.kind else {
                return Err(Self::error("Expected render argument name", token.offset));
            };
            if bindings.iter().any(|(existing, _)| existing == &name) {
                return Err(Self::error("Duplicate render argument", token.offset));
            }
            let equals = lexer.next_token()?;
            if !matches!(equals.kind, TokenKind::Equals) {
                return Err(Self::error(
                    "Expected '=' after render argument name",
                    equals.offset,
                ));
            }
            let value = lexer.next_token()?;
            bindings.push((name, Self::parse_expression_node(lexer, value)?));
        }
        Ok(AstNode::Render { path, bindings })
    }

    fn parse_match(lexer: &mut Lexer<'_>, offset: usize) -> Result<AstNode, Error> {
        let subject = lexer.next_token()?;
        let value = Self::parse_expression_node(lexer, subject)?;
        let open = lexer.next_token()?;
        if !matches!(open.kind, TokenKind::OpenBrace) {
            return Err(Self::error("Expected '{' after match value", open.offset));
        }
        let mut arms = Vec::new();
        let mut wildcard = false;
        loop {
            let token = lexer.next_token()?;
            if matches!(token.kind, TokenKind::CloseBrace) {
                break;
            }
            if matches!(token.kind, TokenKind::EndOfInput) {
                return Err(Self::error("Unterminated match expression", offset));
            }
            if wildcard {
                return Err(Self::error(
                    "Wildcard must be the last match arm",
                    token.offset,
                ));
            }
            let pattern = match token.kind {
                TokenKind::StringLiteral(value) => MatchPattern::String(value),
                TokenKind::AtomLiteral(atom) => MatchPattern::Atom(atom),
                TokenKind::BooleanLiteral(value) => MatchPattern::Boolean(value),
                TokenKind::NullLiteral => MatchPattern::Null,
                TokenKind::Identifier(name) if name == "_" => {
                    wildcard = true;
                    MatchPattern::Wildcard
                }
                _ => {
                    return Err(Self::error(
                        "Expected a literal pattern or wildcard",
                        token.offset,
                    ));
                }
            };
            let arrow = lexer.next_token()?;
            if !matches!(arrow.kind, TokenKind::FatArrow) {
                return Err(Self::error(
                    "Expected '=>' after match pattern",
                    arrow.offset,
                ));
            }
            let result_token = lexer.next_token()?;
            let result = Self::parse_expression_node(lexer, result_token)?;
            arms.push(MatchArm {
                pattern,
                value: result,
            });
            let separator = lexer.next_token()?;
            match separator.kind {
                TokenKind::Comma => {}
                TokenKind::CloseBrace => break,
                TokenKind::EndOfInput => {
                    return Err(Self::error("Unterminated match expression", offset));
                }
                _ => {
                    return Err(Self::error(
                        "Expected ',' or '}' after match arm",
                        separator.offset,
                    ));
                }
            }
        }
        if arms.is_empty() {
            return Err(Self::error("Expected at least one match arm", offset));
        }
        Ok(AstNode::Match {
            value: Box::new(value),
            arms,
        })
    }

    pub(crate) fn parse_identifier(self) -> Result<String, Error> {
        let mut lexer = Lexer::new(self.source, 0);
        let token = lexer.next_token()?;
        match token.kind {
            TokenKind::Identifier(name) if name == self.source => {
                Self::expect_end(&mut lexer)?;
                Ok(name)
            }
            _ => Err(Self::error("Expected an identifier", token.offset)),
        }
    }

    pub(super) fn parse_literal(self) -> Result<Ast, Error> {
        let mut lexer = Lexer::new(self.source, 0);
        let token = lexer.next_token()?;
        let offset = token.offset;
        let root = Self::parse_node(token)?;
        if matches!(root, AstNode::Variable(_)) {
            return Err(Self::error("Expected a literal", offset));
        }
        Self::expect_end(&mut lexer)?;
        Ok(Ast { root })
    }

    fn expect_end(lexer: &mut Lexer<'_>) -> Result<(), Error> {
        let token = lexer.next_token()?;
        if matches!(token.kind, TokenKind::EndOfInput) {
            Ok(())
        } else {
            Err(Self::error("Unexpected trailing content", token.offset))
        }
    }

    fn parse_node(token: Token) -> Result<AstNode, Error> {
        match token.kind {
            TokenKind::StringLiteral(value) => Ok(AstNode::StringLiteral(value)),
            TokenKind::AtomLiteral(atom) => Ok(AstNode::AtomLiteral(atom)),
            TokenKind::NullLiteral => Ok(AstNode::NullLiteral),
            TokenKind::BooleanLiteral(value) => Ok(AstNode::BooleanLiteral(value)),
            TokenKind::Identifier(name) => Ok(AstNode::Variable(name)),
            _ => Err(Self::error("Expected an expression", token.offset)),
        }
    }

    fn error(message: &str, offset: usize) -> Error {
        Error::new(ErrorKind::Parse, message).with_metadata("offset", offset.to_string())
    }
}
